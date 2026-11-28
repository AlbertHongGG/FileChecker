use serde::{Deserialize, Serialize};

/// Unified per-side lifecycle stage covering both Stage 1 (Scanning) and Stage 2 (Content Verification)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "kind", content = "data")]
pub enum SideStage {
    /// Preparing scan or determining drive parameters
    #[default]
    Initializing,

    /// MFT direct sector reads (raw disk DASD read)
    ReadingMftBlocks {
        completed_blocks: usize,
        total_blocks: usize,
    },

    /// Parsing raw MFT records and constructing index in RAM
    BuildingIndex { records_parsed: usize },

    /// Extracting target subtree via in-memory DFS
    ExtractingSubtree { files_indexed: usize },

    /// Win32 large fetch recursive directory scanning
    WalkingDirectories {
        completed_dirs: usize,
        total_dirs: usize,
        files_scanned: usize,
        current_dir: String,
    },

    /// Stage 2 hardware-aware content verification (per-side real I/O progress)
    VerifyingContent {
        strategy: String,
        completed_files: usize,
        total_files: usize,
        completed_bytes: u64,
        total_bytes: u64,
        current_file: String,
    },

    /// Side completed successfully
    Completed { total_files: usize },

    /// Cancelled by user
    Cancelled,

    /// Failed with error
    Failed { error: String },
}

/// Independent progress state for one side (Dir A or Dir B)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SideProgress {
    pub engine: String,
    pub is_hdd: bool,
    pub percent: u8,
    pub stage: SideStage,
}

impl SideProgress {
    pub fn new(engine: String, is_hdd: bool, stage: SideStage) -> Self {
        let percent = match &stage {
            SideStage::Initializing => 0,
            SideStage::ReadingMftBlocks {
                completed_blocks,
                total_blocks,
            } => {
                if *total_blocks > 0 {
                    ((*completed_blocks as f64 / *total_blocks as f64) * 100.0).min(95.0) as u8
                } else {
                    0
                }
            }
            SideStage::BuildingIndex { .. } => 96,
            SideStage::ExtractingSubtree { .. } => 98,
            SideStage::WalkingDirectories {
                completed_dirs,
                total_dirs,
                ..
            } => {
                if *total_dirs > 0 {
                    ((*completed_dirs as f64 / *total_dirs as f64) * 100.0).min(99.0) as u8
                } else {
                    0
                }
            }
            SideStage::VerifyingContent {
                completed_files,
                total_files,
                completed_bytes,
                total_bytes,
                ..
            } => {
                if *total_bytes > 0 {
                    ((*completed_bytes as f64 / *total_bytes as f64) * 100.0).min(100.0) as u8
                } else if *total_files > 0 {
                    ((*completed_files as f64 / *total_files as f64) * 100.0).min(100.0) as u8
                } else {
                    100
                }
            }
            SideStage::Completed { .. } => 100,
            SideStage::Cancelled => 0,
            SideStage::Failed { .. } => 0,
        };
        Self {
            engine,
            is_hdd,
            percent,
            stage,
        }
    }
}

/// Strictly symmetric dual-pane progress payload transmitted over Tauri IPC
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompareProgressPayload {
    pub request_id: u64,
    pub side_a: SideProgress,
    pub side_b: SideProgress,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncProgressPayload {
    pub current: usize,
    pub total: usize,
    pub current_file: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compare_progress_serde_scanning() {
        let stage = SideStage::ReadingMftBlocks {
            completed_blocks: 190,
            total_blocks: 225,
        };
        let progress = SideProgress::new("HDD (MFT)".to_string(), true, stage);
        assert_eq!(progress.percent, 84);

        let payload = CompareProgressPayload {
            request_id: 1,
            side_a: SideProgress::new(
                "SSD (MFT)".to_string(),
                false,
                SideStage::Completed {
                    total_files: 136047,
                },
            ),
            side_b: progress,
        };

        let json = serde_json::to_string(&payload).expect("Serialize to JSON");
        assert!(json.contains("\"request_id\":1"));
        assert!(json.contains("\"kind\":\"ReadingMftBlocks\""));
        assert!(json.contains("\"completed_blocks\":190"));

        let deserialized: CompareProgressPayload =
            serde_json::from_str(&json).expect("Deserialize from JSON");
        assert_eq!(payload, deserialized);
    }

    #[test]
    fn test_compare_progress_serde_verifying() {
        let ver_stage = SideStage::VerifyingContent {
            strategy: "Streaming Byte Compare".to_string(),
            completed_files: 5,
            total_files: 10,
            completed_bytes: 512,
            total_bytes: 1024,
            current_file: "data/archive.bin".to_string(),
        };
        let side_a = SideProgress::new("SSD (MFT)".to_string(), false, ver_stage.clone());
        let side_b = SideProgress::new("HDD (MFT)".to_string(), true, ver_stage);
        assert_eq!(side_a.percent, 50);

        let payload = CompareProgressPayload {
            request_id: 2,
            side_a,
            side_b,
        };

        let json = serde_json::to_string(&payload).expect("Serialize to JSON");
        assert!(json.contains("\"kind\":\"VerifyingContent\""));
        assert!(json.contains("\"completed_bytes\":512"));

        let deserialized: CompareProgressPayload =
            serde_json::from_str(&json).expect("Deserialize from JSON");
        assert_eq!(payload, deserialized);
    }
}
