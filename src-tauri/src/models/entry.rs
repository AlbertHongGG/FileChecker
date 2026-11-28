use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum CompareMode {
    /// Fast comparison using file size and last modified timestamp (ms).
    #[default]
    MetadataFast,
    /// Strict content verification using hardware-aware byte comparison / BLAKE3.
    ContentStrict,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompareOptions {
    pub prune_ignored: bool,
    pub compare_mode: CompareMode,
}

impl Default for CompareOptions {
    fn default() -> Self {
        Self {
            prune_ignored: true,
            compare_mode: CompareMode::MetadataFast,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ScanSide {
    A,
    B,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ScanWarningKind {
    AccessDenied,
    ReadError,
    ReparsePointSkipped,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScanWarning {
    pub side: ScanSide,
    pub relative_path: String,
    pub kind: ScanWarningKind,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileMetadata {
    pub size: u64,
    pub modified_timestamp: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type")]
pub enum DiffKind {
    Identical,
    OnlyInA,
    OnlyInB,
    TypeConflict {
        a_is_dir: bool,
        b_is_dir: bool,
    },
    Modified {
        a_newer: bool,
        b_newer: bool,
        same_time: bool,
        content_mismatch: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UnifiedEntry {
    pub relative_path: String,
    pub name: String,
    pub is_dir: bool,
    pub diff_kind: DiffKind,
    pub meta_a: Option<FileMetadata>,
    pub meta_b: Option<FileMetadata>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompareResult {
    pub request_id: u64,
    pub entries: Vec<UnifiedEntry>,
    pub warnings: Vec<ScanWarning>,
    pub compare_mode: CompareMode,
    pub verified_files: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileDiffPayload {
    pub content_a: String,
    pub content_b: String,
    pub is_binary: bool,
    pub is_too_large: bool,
    pub size_a: u64,
    pub size_b: u64,
}
