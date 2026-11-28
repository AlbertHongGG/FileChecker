use crate::core::scanner::ScanObserver;
use crate::error::{AppError, AppResult};
use crate::models::{DiffKind, ScanSide, ScanWarning, ScanWarningKind, UnifiedEntry};
use crate::platform::windows::win32_fs::to_extended_path;
use rayon::prelude::*;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

const CHUNK_SIZE: usize = 256 * 1024; // 256 KB buffer per stream

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentMatch {
    Identical,
    Different,
}

#[derive(Debug)]
pub enum VerifyIoError {
    SideError { side: ScanSide, err: std::io::Error },
    Cancelled,
}

pub trait ContentVerifier: Send + Sync {
    fn label(&self) -> &'static str;

    fn verify_pair(
        &self,
        path_a: &Path,
        path_b: &Path,
        cancel_token: &AtomicBool,
        on_side_bytes: &mut dyn FnMut(ScanSide, u64),
    ) -> Result<ContentMatch, VerifyIoError>;
}

fn open_file_extended(path: &Path, side: ScanSide) -> Result<File, VerifyIoError> {
    let ext = to_extended_path(path);
    File::open(&ext).map_err(|err| VerifyIoError::SideError { side, err })
}

fn read_exact_or_eof(
    file: &mut File,
    buf: &mut [u8],
    side: ScanSide,
) -> Result<usize, VerifyIoError> {
    let mut filled = 0usize;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(err) => return Err(VerifyIoError::SideError { side, err }),
        }
    }
    Ok(filled)
}

/// Dual-stream byte-by-byte comparator with Early-Exit on the first differing chunk.
/// Optimal for SSDs and cross-drive pairs.
pub struct StreamingByteVerifier;

impl ContentVerifier for StreamingByteVerifier {
    fn label(&self) -> &'static str {
        "Strict · Byte Compare"
    }

    fn verify_pair(
        &self,
        path_a: &Path,
        path_b: &Path,
        cancel_token: &AtomicBool,
        on_side_bytes: &mut dyn FnMut(ScanSide, u64),
    ) -> Result<ContentMatch, VerifyIoError> {
        if cancel_token.load(Ordering::Relaxed) {
            return Err(VerifyIoError::Cancelled);
        }

        let mut file_a = open_file_extended(path_a, ScanSide::A)?;
        let mut file_b = open_file_extended(path_b, ScanSide::B)?;

        let mut buf_a = vec![0u8; CHUNK_SIZE];
        let mut buf_b = vec![0u8; CHUNK_SIZE];

        loop {
            if cancel_token.load(Ordering::Relaxed) {
                return Err(VerifyIoError::Cancelled);
            }

            let n_a = read_exact_or_eof(&mut file_a, &mut buf_a, ScanSide::A)?;
            let n_b = read_exact_or_eof(&mut file_b, &mut buf_b, ScanSide::B)?;

            if n_a > 0 {
                on_side_bytes(ScanSide::A, n_a as u64);
            }
            if n_b > 0 {
                on_side_bytes(ScanSide::B, n_b as u64);
            }

            if n_a != n_b {
                return Ok(ContentMatch::Different);
            }
            if n_a == 0 {
                return Ok(ContentMatch::Identical);
            }

            if buf_a[..n_a] != buf_b[..n_b] {
                return Ok(ContentMatch::Different);
            }
        }
    }
}

/// Sequential BLAKE3 hasher: reads Side A completely, then Side B completely.
/// Prevents HDD head thrashing when both directories reside on the same physical spinning disk.
pub struct SequentialHashVerifier;

impl SequentialHashVerifier {
    fn hash_file(
        path: &Path,
        side: ScanSide,
        cancel_token: &AtomicBool,
        on_side_bytes: &mut dyn FnMut(ScanSide, u64),
    ) -> Result<blake3::Hash, VerifyIoError> {
        let mut file = open_file_extended(path, side)?;
        let mut hasher = blake3::Hasher::new();
        let mut buf = vec![0u8; CHUNK_SIZE];

        loop {
            if cancel_token.load(Ordering::Relaxed) {
                return Err(VerifyIoError::Cancelled);
            }

            let n = read_exact_or_eof(&mut file, &mut buf, side)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            on_side_bytes(side, n as u64);
        }

        Ok(hasher.finalize())
    }
}

impl ContentVerifier for SequentialHashVerifier {
    fn label(&self) -> &'static str {
        "Strict · BLAKE3 (HDD)"
    }

    fn verify_pair(
        &self,
        path_a: &Path,
        path_b: &Path,
        cancel_token: &AtomicBool,
        on_side_bytes: &mut dyn FnMut(ScanSide, u64),
    ) -> Result<ContentMatch, VerifyIoError> {
        let hash_a = Self::hash_file(path_a, ScanSide::A, cancel_token, on_side_bytes)?;
        let hash_b = Self::hash_file(path_b, ScanSide::B, cancel_token, on_side_bytes)?;

        if hash_a == hash_b {
            Ok(ContentMatch::Identical)
        } else {
            Ok(ContentMatch::Different)
        }
    }
}

/// Symmetric dual-pane verification tracker that feeds live per-side progress directly
/// into `observer_a` and `observer_b` without breaking the 2-column layout invariant.
pub struct VerificationTracker {
    strategy: String,
    total_files: usize,
    total_bytes: u64,
    completed_files: AtomicUsize,
    bytes_a: AtomicU64,
    bytes_b: AtomicU64,
    current_file: RwLock<String>,
    observer_a: Arc<ScanObserver>,
    observer_b: Arc<ScanObserver>,
}

impl VerificationTracker {
    pub fn new(
        strategy: &str,
        total_files: usize,
        total_bytes: u64,
        observer_a: Arc<ScanObserver>,
        observer_b: Arc<ScanObserver>,
    ) -> Self {
        let tracker = Self {
            strategy: strategy.to_string(),
            total_files,
            total_bytes,
            completed_files: AtomicUsize::new(0),
            bytes_a: AtomicU64::new(0),
            bytes_b: AtomicU64::new(0),
            current_file: RwLock::new(String::new()),
            observer_a,
            observer_b,
        };
        tracker.sync_observers();
        tracker
    }

    pub fn set_current_file(&self, rel: &str) {
        if let Ok(mut lock) = self.current_file.write() {
            *lock = rel.to_string();
        }
    }

    pub fn add_side_bytes(&self, side: ScanSide, delta: u64) {
        let prev = match side {
            ScanSide::A => self.bytes_a.fetch_add(delta, Ordering::Relaxed),
            ScanSide::B => self.bytes_b.fetch_add(delta, Ordering::Relaxed),
        };
        // Push update roughly every 1 MB per side to keep UI live on large files with minimal locking
        if (prev + delta) / (1024 * 1024) != prev / (1024 * 1024) {
            self.sync_observers();
        }
    }

    pub fn finish_file(&self, remaining_a: u64, remaining_b: u64) {
        if remaining_a > 0 {
            self.bytes_a.fetch_add(remaining_a, Ordering::Relaxed);
        }
        if remaining_b > 0 {
            self.bytes_b.fetch_add(remaining_b, Ordering::Relaxed);
        }
        self.completed_files.fetch_add(1, Ordering::Relaxed);
        self.sync_observers();
    }

    pub fn sync_observers(&self) {
        let completed_files = self.completed_files.load(Ordering::Relaxed);
        let completed_a = self.bytes_a.load(Ordering::Relaxed).min(self.total_bytes);
        let completed_b = self.bytes_b.load(Ordering::Relaxed).min(self.total_bytes);
        let current = self
            .current_file
            .read()
            .map(|s| s.clone())
            .unwrap_or_default();

        self.observer_a.set_verifying_content(
            &self.strategy,
            completed_files,
            self.total_files,
            completed_a,
            self.total_bytes,
            &current,
        );
        self.observer_b.set_verifying_content(
            &self.strategy,
            completed_files,
            self.total_files,
            completed_b,
            self.total_bytes,
            &current,
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationSchedule {
    Parallel { threads: usize },
    Sequential,
}

fn verify_single_entry(
    verifier: &dyn ContentVerifier,
    root_a: &Path,
    root_b: &Path,
    entry: &UnifiedEntry,
    cancel_token: &AtomicBool,
    tracker: &VerificationTracker,
) -> Result<(Option<DiffKind>, Option<ScanWarning>), AppError> {
    if cancel_token.load(Ordering::Relaxed) {
        return Err(AppError::ScanCancelled);
    }

    tracker.set_current_file(&entry.relative_path);

    let file_size = entry.meta_a.as_ref().map(|m| m.size).unwrap_or(0);
    let path_a = root_a.join(&entry.relative_path);
    let path_b = root_b.join(&entry.relative_path);

    let mut reported_a = 0u64;
    let mut reported_b = 0u64;
    let res = verifier.verify_pair(&path_a, &path_b, cancel_token, &mut |side, delta| {
        match side {
            ScanSide::A => reported_a = reported_a.saturating_add(delta),
            ScanSide::B => reported_b = reported_b.saturating_add(delta),
        }
        tracker.add_side_bytes(side, delta);
    });

    // Account for early-exit skipped bytes so both sides reach 100% cleanly
    let remaining_a = file_size.saturating_sub(reported_a);
    let remaining_b = file_size.saturating_sub(reported_b);
    tracker.finish_file(remaining_a, remaining_b);

    match res {
        Ok(ContentMatch::Identical) => Ok((Some(DiffKind::Identical), None)),
        Ok(ContentMatch::Different) => {
            let (ts_a, ts_b) = match (&entry.meta_a, &entry.meta_b) {
                (Some(a), Some(b)) => (a.modified_timestamp, b.modified_timestamp),
                _ => (0, 0),
            };
            Ok((
                Some(DiffKind::Modified {
                    a_newer: ts_a > ts_b,
                    b_newer: ts_b > ts_a,
                    same_time: ts_a == ts_b,
                    content_mismatch: true,
                }),
                None,
            ))
        }
        Err(VerifyIoError::Cancelled) => Err(AppError::ScanCancelled),
        Err(VerifyIoError::SideError { side, err }) => {
            let kind = if err.kind() == ErrorKind::PermissionDenied {
                ScanWarningKind::AccessDenied
            } else {
                ScanWarningKind::ReadError
            };
            Ok((
                None,
                Some(ScanWarning {
                    side,
                    relative_path: entry.relative_path.clone(),
                    kind,
                    message: format!("Content verification failed: {}", err),
                }),
            ))
        }
    }
}

/// Runs Stage 2 verification on all candidate indices in-place, respecting disk topology and cancellation.
pub fn run_content_verification(
    entries: &mut [UnifiedEntry],
    candidate_indices: &[usize],
    root_a: &Path,
    root_b: &Path,
    verifier: &dyn ContentVerifier,
    schedule: VerificationSchedule,
    cancel_token: &Arc<AtomicBool>,
    tracker: &VerificationTracker,
) -> AppResult<Vec<ScanWarning>> {
    if candidate_indices.is_empty() {
        return Ok(Vec::new());
    }

    let warnings_mutex: Mutex<Vec<ScanWarning>> = Mutex::new(Vec::new());
    let updates: Vec<(usize, Option<DiffKind>)> = match schedule {
        VerificationSchedule::Sequential => {
            let mut out = Vec::with_capacity(candidate_indices.len());
            for &idx in candidate_indices {
                let (new_kind, warn) = verify_single_entry(
                    verifier,
                    root_a,
                    root_b,
                    &entries[idx],
                    cancel_token,
                    tracker,
                )?;
                if let Some(w) = warn {
                    warnings_mutex.lock().unwrap().push(w);
                }
                out.push((idx, new_kind));
            }
            out
        }
        VerificationSchedule::Parallel { threads } => {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .map_err(|e| AppError::TaskExecution(e.to_string()))?;

            pool.install(|| {
                candidate_indices
                    .par_iter()
                    .map(|&idx| {
                        let (new_kind, warn) = verify_single_entry(
                            verifier,
                            root_a,
                            root_b,
                            &entries[idx],
                            cancel_token,
                            tracker,
                        )?;
                        if let Some(w) = warn {
                            warnings_mutex.lock().unwrap().push(w);
                        }
                        Ok((idx, new_kind))
                    })
                    .collect::<AppResult<Vec<_>>>()
            })?
        }
    };

    for (idx, maybe_kind) in updates {
        if let Some(kind) = maybe_kind {
            entries[idx].diff_kind = kind;
        }
    }

    Ok(warnings_mutex.into_inner().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_test_dir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("fc_verify_{}_{}", tag, nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_streaming_and_hash_verifiers_detect_1byte_diff() {
        let dir = temp_test_dir("1byte");
        let file_a = dir.join("a.bin");
        let file_b = dir.join("b.bin");
        let file_c = dir.join("c.bin");

        let mut data_a = vec![0xABu8; 300_000];
        let data_c = data_a.clone();
        let mut data_b = data_a.clone();
        data_b[299_999] = 0xCD; // 1-byte difference at the very end

        fs::write(&file_a, &data_a).unwrap();
        fs::write(&file_b, &data_b).unwrap();
        fs::write(&file_c, &data_c).unwrap();

        let cancel = AtomicBool::new(false);

        let stream = StreamingByteVerifier;
        assert_eq!(
            stream
                .verify_pair(&file_a, &file_b, &cancel, &mut |_, _| {})
                .unwrap(),
            ContentMatch::Different
        );
        assert_eq!(
            stream
                .verify_pair(&file_a, &file_c, &cancel, &mut |_, _| {})
                .unwrap(),
            ContentMatch::Identical
        );

        let seq = SequentialHashVerifier;
        assert_eq!(
            seq.verify_pair(&file_a, &file_b, &cancel, &mut |_, _| {})
                .unwrap(),
            ContentMatch::Different
        );
        assert_eq!(
            seq.verify_pair(&file_a, &file_c, &cancel, &mut |_, _| {})
                .unwrap(),
            ContentMatch::Identical
        );

        // Ensure early-exit stops before reading entire file when diff is at byte 0
        data_a[0] = 0x00;
        fs::write(&file_a, &data_a).unwrap();
        let mut bytes_read_a = 0u64;
        assert_eq!(
            stream
                .verify_pair(&file_a, &file_c, &cancel, &mut |side, n| {
                    if side == ScanSide::A {
                        bytes_read_a += n;
                    }
                })
                .unwrap(),
            ContentMatch::Different
        );
        assert_eq!(bytes_read_a, CHUNK_SIZE as u64);

        let _ = fs::remove_dir_all(&dir);
    }
}
