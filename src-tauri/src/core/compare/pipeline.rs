use super::structural::StructuralComparator;
use super::verifier::{
    run_content_verification, ContentVerifier, SequentialHashVerifier, StreamingByteVerifier,
    VerificationSchedule, VerificationTracker,
};
use crate::core::scanner::ntfs::{MftIndexStore, NtfsMftEngine};
use crate::core::scanner::win32_engine::Win32LargeFetchEngine;
use crate::core::scanner::{ScanEngine, ScanObserver, ScanPolicy};
use crate::error::{AppError, AppResult};
use crate::models::{
    CompareMode, CompareOptions, CompareProgressPayload, CompareResult, ScanSide,
};
use crate::platform::{probe_volume, EngineKind, MediaType};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct ComparePipeline;

impl ComparePipeline {
    pub fn execute<F>(
        path_a: &Path,
        path_b: &Path,
        request_id: u64,
        options: &CompareOptions,
        mft_store: Arc<MftIndexStore>,
        cancel_token: Arc<AtomicBool>,
        on_progress: F,
    ) -> AppResult<CompareResult>
    where
        F: Fn(CompareProgressPayload) + Send + Sync + 'static,
    {
        if !path_a.exists() {
            return Err(AppError::DirectoryNotFound(format!(
                "Directory A does not exist: {}",
                path_a.display()
            )));
        }
        if !path_b.exists() {
            return Err(AppError::DirectoryNotFound(format!(
                "Directory B does not exist: {}",
                path_b.display()
            )));
        }

        let cap_a = probe_volume(path_a);
        let cap_b = probe_volume(path_b);

        let engine_kind_a = cap_a.recommended_engine();
        let engine_kind_b = cap_b.recommended_engine();

        let engine_str_a = cap_a.engine_badge().label();
        let engine_str_b = cap_b.engine_badge().label();

        let is_hdd_a = cap_a.media_type == MediaType::Hdd;
        let is_hdd_b = cap_b.media_type == MediaType::Hdd;

        let engine_a: Box<dyn ScanEngine> = match engine_kind_a {
            EngineKind::NtfsMft => Box::new(NtfsMftEngine::new(mft_store.clone(), is_hdd_a)),
            EngineKind::Win32LargeFetchSsd => Box::new(Win32LargeFetchEngine::new(false)),
            EngineKind::Win32LargeFetchHdd => Box::new(Win32LargeFetchEngine::new(true)),
        };

        let engine_b: Box<dyn ScanEngine> = match engine_kind_b {
            EngineKind::NtfsMft => Box::new(NtfsMftEngine::new(mft_store, is_hdd_b)),
            EngineKind::Win32LargeFetchSsd => Box::new(Win32LargeFetchEngine::new(false)),
            EngineKind::Win32LargeFetchHdd => Box::new(Win32LargeFetchEngine::new(true)),
        };

        let observer_a = Arc::new(ScanObserver::new(cancel_token.clone(), &engine_str_a));
        let observer_b = Arc::new(ScanObserver::new(cancel_token.clone(), &engine_str_b));

        // Symmetric dual-pane progress ticker covering both Stage 1 and Stage 2
        let ticker_stop = Arc::new(AtomicBool::new(false));
        let ticker_stop_clone = ticker_stop.clone();
        let cancel_ticker = cancel_token.clone();
        let obs_a_clone = observer_a.clone();
        let obs_b_clone = observer_b.clone();

        let ticker_handle = std::thread::spawn(move || {
            while !ticker_stop_clone.load(Ordering::Relaxed)
                && !cancel_ticker.load(Ordering::Relaxed)
            {
                std::thread::sleep(std::time::Duration::from_millis(50));
                on_progress(CompareProgressPayload {
                    request_id,
                    side_a: obs_a_clone.snapshot(is_hdd_a),
                    side_b: obs_b_clone.snapshot(is_hdd_b),
                });
            }
        });

        let policy = ScanPolicy::new(options.prune_ignored);

        let same_physical_hdd = is_hdd_a
            && is_hdd_b
            && cap_a.disk_number.is_some()
            && cap_a.disk_number == cap_b.disk_number;

        let should_serialize_scan = same_physical_hdd
            && (engine_kind_a != EngineKind::NtfsMft || engine_kind_b != EngineKind::NtfsMft);

        let (res_a, res_b) = if should_serialize_scan {
            let res_a = engine_a.scan(path_a, ScanSide::A, &policy, &observer_a);
            let res_b = if res_a.is_ok() {
                engine_b.scan(path_b, ScanSide::B, &policy, &observer_b)
            } else {
                Err(AppError::ScanCancelled)
            };
            (res_a, res_b)
        } else {
            rayon::join(
                || engine_a.scan(path_a, ScanSide::A, &policy, &observer_a),
                || engine_b.scan(path_b, ScanSide::B, &policy, &observer_b),
            )
        };

        let out_a = match res_a {
            Ok(v) => v,
            Err(e) => {
                ticker_stop.store(true, Ordering::Relaxed);
                let _ = ticker_handle.join();
                return Err(e);
            }
        };
        let out_b = match res_b {
            Ok(v) => v,
            Err(e) => {
                ticker_stop.store(true, Ordering::Relaxed);
                let _ = ticker_handle.join();
                return Err(e);
            }
        };

        let mut warnings = out_a.warnings;
        warnings.extend(out_b.warnings);

        // Stage 1: Structural & Metadata comparison
        let mut structural =
            StructuralComparator::compare(out_a.entries, out_b.entries, options.compare_mode);

        // Stage 2: Hardware-aware Content Verification (feeds directly into observer_a & observer_b)
        let verified_files = if options.compare_mode == CompareMode::ContentStrict
            && !structural.verify_candidates.is_empty()
        {
            let candidate_count = structural.verify_candidates.len();
            let total_bytes: u64 = structural
                .verify_candidates
                .iter()
                .map(|&idx| {
                    structural.entries[idx]
                        .meta_a
                        .as_ref()
                        .map(|m| m.size)
                        .unwrap_or(0)
                })
                .sum();

            let (verifier, schedule): (Box<dyn ContentVerifier>, VerificationSchedule) =
                if same_physical_hdd {
                    (
                        Box::new(SequentialHashVerifier),
                        VerificationSchedule::Sequential,
                    )
                } else if is_hdd_a || is_hdd_b {
                    (
                        Box::new(StreamingByteVerifier),
                        VerificationSchedule::Sequential,
                    )
                } else {
                    (
                        Box::new(StreamingByteVerifier),
                        VerificationSchedule::Parallel { threads: 4 },
                    )
                };

            let tracker = VerificationTracker::new(
                verifier.label(),
                candidate_count,
                total_bytes,
                observer_a.clone(),
                observer_b.clone(),
            );

            let ver_res = run_content_verification(
                &mut structural.entries,
                &structural.verify_candidates,
                path_a,
                path_b,
                verifier.as_ref(),
                schedule,
                &cancel_token,
                &tracker,
            );

            ticker_stop.store(true, Ordering::Relaxed);
            let _ = ticker_handle.join();

            let ver_warnings = ver_res?;
            warnings.extend(ver_warnings);
            candidate_count
        } else {
            ticker_stop.store(true, Ordering::Relaxed);
            let _ = ticker_handle.join();
            0
        };

        // Sort warnings deterministically by path then side
        warnings.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));

        Ok(CompareResult {
            request_id,
            entries: structural.entries,
            warnings,
            compare_mode: options.compare_mode,
            verified_files,
        })
    }
}
