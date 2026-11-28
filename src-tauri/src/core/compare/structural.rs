use crate::models::{CompareMode, DiffKind, FileMetadata, UnifiedEntry};
use rayon::prelude::*;
use rustc_hash::FxHashMap;

pub struct StructuralDiffOutput {
    pub entries: Vec<UnifiedEntry>,
    /// Indices into `entries` that require Stage 2 content verification.
    pub verify_candidates: Vec<usize>,
}

pub struct StructuralComparator;

impl StructuralComparator {
    pub fn compare(
        map_a: FxHashMap<String, FileMetadata>,
        mut map_b: FxHashMap<String, FileMetadata>,
        mode: CompareMode,
    ) -> StructuralDiffOutput {
        let mut entries = Vec::with_capacity(map_a.len() + map_b.len());

        for (rel, meta_a) in map_a {
            let meta_b = map_b.remove(&rel);

            let name = match rel.rfind('/') {
                Some(idx) => rel[idx + 1..].to_string(),
                None => rel.clone(),
            };

            let (is_dir, diff_kind) = match &meta_b {
                None => (meta_a.is_dir, DiffKind::OnlyInA),
                Some(b) => {
                    if meta_a.is_dir && b.is_dir {
                        (true, DiffKind::Identical)
                    } else if meta_a.is_dir != b.is_dir {
                        // Keep is_dir = true so descendants of the directory side stay attached in the UI tree
                        (
                            true,
                            DiffKind::TypeConflict {
                                a_is_dir: meta_a.is_dir,
                                b_is_dir: b.is_dir,
                            },
                        )
                    } else if meta_a.size != b.size {
                        (
                            false,
                            DiffKind::Modified {
                                a_newer: meta_a.modified_timestamp > b.modified_timestamp,
                                b_newer: b.modified_timestamp > meta_a.modified_timestamp,
                                same_time: meta_a.modified_timestamp == b.modified_timestamp,
                                content_mismatch: false,
                            },
                        )
                    } else if meta_a.size == 0 {
                        // Two 0-byte files are guaranteed byte-identical
                        (false, DiffKind::Identical)
                    } else if meta_a.modified_timestamp == b.modified_timestamp {
                        (false, DiffKind::Identical)
                    } else {
                        (
                            false,
                            DiffKind::Modified {
                                a_newer: meta_a.modified_timestamp > b.modified_timestamp,
                                b_newer: b.modified_timestamp > meta_a.modified_timestamp,
                                same_time: false,
                                content_mismatch: false,
                            },
                        )
                    }
                }
            };

            entries.push(UnifiedEntry {
                relative_path: rel,
                name,
                is_dir,
                diff_kind,
                meta_a: Some(meta_a),
                meta_b,
            });
        }

        // Remaining elements in map_b exist only in B
        for (rel, meta_b) in map_b {
            let name = match rel.rfind('/') {
                Some(idx) => rel[idx + 1..].to_string(),
                None => rel.clone(),
            };

            let is_dir = meta_b.is_dir;

            entries.push(UnifiedEntry {
                relative_path: rel,
                name,
                is_dir,
                diff_kind: DiffKind::OnlyInB,
                meta_a: None,
                meta_b: Some(meta_b),
            });
        }

        // Parallel unstable sort in-place by relative_path
        entries.par_sort_unstable_by(|a, b| a.relative_path.cmp(&b.relative_path));

        // Collect Stage 2 candidates ONLY in ContentStrict mode:
        // both sides are files with identical non-zero size.
        let verify_candidates = if mode == CompareMode::ContentStrict {
            entries
                .iter()
                .enumerate()
                .filter_map(|(idx, e)| {
                    if e.is_dir {
                        return None;
                    }
                    if let (Some(a), Some(b)) = (&e.meta_a, &e.meta_b) {
                        if !a.is_dir && !b.is_dir && a.size > 0 && a.size == b.size {
                            return Some(idx);
                        }
                    }
                    None
                })
                .collect()
        } else {
            Vec::new()
        };

        StructuralDiffOutput {
            entries,
            verify_candidates,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_identical_and_strict_candidate_selection() {
        let mut a = FxHashMap::default();
        let mut b = FxHashMap::default();

        a.insert(
            "same.bin".to_string(),
            FileMetadata {
                size: 100,
                modified_timestamp: 1000,
                is_dir: false,
            },
        );
        b.insert(
            "same.bin".to_string(),
            FileMetadata {
                size: 100,
                modified_timestamp: 1000,
                is_dir: false,
            },
        );
        a.insert(
            "empty.txt".to_string(),
            FileMetadata {
                size: 0,
                modified_timestamp: 1000,
                is_dir: false,
            },
        );
        b.insert(
            "empty.txt".to_string(),
            FileMetadata {
                size: 0,
                modified_timestamp: 2000,
                is_dir: false,
            },
        );

        let fast = StructuralComparator::compare(a.clone(), b.clone(), CompareMode::MetadataFast);
        assert_eq!(fast.entries.len(), 2);
        assert!(fast.verify_candidates.is_empty());

        let strict = StructuralComparator::compare(a, b, CompareMode::ContentStrict);
        assert_eq!(strict.entries.len(), 2);
        // Only same.bin (size > 0) should be verified; empty.txt is guaranteed identical
        assert_eq!(strict.verify_candidates.len(), 1);
        assert_eq!(
            strict.entries[strict.verify_candidates[0]].relative_path,
            "same.bin"
        );
    }

    #[test]
    fn test_type_conflict_detection() {
        let mut a = FxHashMap::default();
        let mut b = FxHashMap::default();

        a.insert(
            "item".to_string(),
            FileMetadata {
                size: 0,
                modified_timestamp: 0,
                is_dir: true,
            },
        );
        b.insert(
            "item".to_string(),
            FileMetadata {
                size: 42,
                modified_timestamp: 1000,
                is_dir: false,
            },
        );

        let res = StructuralComparator::compare(a, b, CompareMode::ContentStrict);
        assert_eq!(res.entries.len(), 1);
        assert!(res.verify_candidates.is_empty());
        assert_eq!(
            res.entries[0].diff_kind,
            DiffKind::TypeConflict {
                a_is_dir: true,
                b_is_dir: false
            }
        );
    }
}
