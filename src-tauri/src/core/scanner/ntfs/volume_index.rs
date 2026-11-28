use super::record_parser::{MftNode, MftRecordFragment};
use super::volume_reader::VolumeUsnState;
use crate::core::scanner::{ScanObserver, ScanOutput, ScanPolicy};
use crate::error::{AppError, AppResult};
use crate::models::{FileMetadata, ScanSide, ScanWarning, ScanWarningKind};
use rustc_hash::FxHashMap;

#[derive(Debug, Clone, Copy)]
pub struct ChildLinkRef {
    pub node_idx: u32,
    pub link_idx: u16,
}

pub struct MftVolumeIndex {
    pub drive_letter: char,
    pub usn_state: Option<VolumeUsnState>,
    pub parent_to_children: FxHashMap<u64, Vec<ChildLinkRef>>,
    pub nodes: Vec<MftNode>,
}

impl MftVolumeIndex {
    /// Cancellable index builder: checks `is_cancelled` periodically so stale scans
    /// abort immediately and release the per-drive lock.
    pub fn try_build(
        drive_letter: char,
        usn_state: Option<VolumeUsnState>,
        fragments: Vec<MftRecordFragment>,
        is_cancelled: impl Fn() -> bool,
    ) -> AppResult<Self> {
        let mut base_fragments: Vec<MftRecordFragment> = Vec::with_capacity(fragments.len());
        let mut extensions: FxHashMap<u64, Vec<MftRecordFragment>> = FxHashMap::default();

        for (i, frag) in fragments.into_iter().enumerate() {
            if i % 4096 == 0 && is_cancelled() {
                return Err(AppError::ScanCancelled);
            }
            if frag.is_extension {
                extensions.entry(frag.record_id).or_default().push(frag);
            } else {
                base_fragments.push(frag);
            }
        }

        let mut nodes = Vec::with_capacity(base_fragments.len());
        let mut parent_to_children: FxHashMap<u64, Vec<ChildLinkRef>> = FxHashMap::default();
        parent_to_children.reserve(base_fragments.len() / 2);

        for (i, mut base) in base_fragments.into_iter().enumerate() {
            if i % 4096 == 0 && is_cancelled() {
                return Err(AppError::ScanCancelled);
            }

            if let Some(ext_list) = extensions.remove(&base.record_id) {
                for ext in ext_list {
                    base.merge_from(ext);
                }
            }

            if let Some(node) = base.into_node() {
                let node_idx = nodes.len() as u32;
                for (link_idx, link) in node.links.iter().enumerate() {
                    if let Ok(link_idx_u16) = u16::try_from(link_idx) {
                        parent_to_children
                            .entry(link.parent_id)
                            .or_default()
                            .push(ChildLinkRef {
                                node_idx,
                                link_idx: link_idx_u16,
                            });
                    }
                }
                nodes.push(node);
            }
        }

        Ok(Self {
            drive_letter,
            usn_state,
            parent_to_children,
            nodes,
        })
    }

    /// Extract a subtree rooted at `target_frn` applying `policy` prune rules in O(1) per node.
    pub fn extract_subtree(
        &self,
        target_frn: u64,
        side: ScanSide,
        policy: &ScanPolicy,
        observer: &ScanObserver,
    ) -> AppResult<ScanOutput> {
        let mut snapshot = FxHashMap::default();
        let mut warnings = Vec::new();
        let mut stack: Vec<(u64, String)> = vec![(target_frn, String::new())];
        let mut file_count = 0usize;

        observer.set_extracting_subtree(0);

        while let Some((parent_id, prefix)) = stack.pop() {
            if observer.is_cancelled() {
                return Err(AppError::ScanCancelled);
            }

            if let Some(children_refs) = self.parent_to_children.get(&parent_id) {
                for &c_ref in children_refs {
                    let child = &self.nodes[c_ref.node_idx as usize];
                    if child.record_id == parent_id {
                        continue; // Guard against cyclic self-reference
                    }
                    let Some(link) = child.links.get(c_ref.link_idx as usize) else {
                        continue;
                    };

                    if child.is_dir {
                        if policy.should_prune(&link.name) {
                            continue;
                        }

                        let rel_path = if prefix.is_empty() {
                            link.name.to_string()
                        } else {
                            format!("{}/{}", prefix, link.name)
                        };

                        if child.is_reparse_point {
                            warnings.push(ScanWarning {
                                side,
                                relative_path: rel_path,
                                kind: ScanWarningKind::ReparsePointSkipped,
                                message: "Directory junction or symbolic link was not traversed"
                                    .to_string(),
                            });
                            continue;
                        }

                        snapshot.insert(
                            rel_path.clone(),
                            FileMetadata {
                                size: 0,
                                modified_timestamp: 0,
                                is_dir: true,
                            },
                        );

                        stack.push((child.record_id, rel_path));
                    } else {
                        let rel_path = if prefix.is_empty() {
                            link.name.to_string()
                        } else {
                            format!("{}/{}", prefix, link.name)
                        };

                        snapshot.insert(
                            rel_path,
                            FileMetadata {
                                size: child.size,
                                modified_timestamp: child.modified_timestamp,
                                is_dir: false,
                            },
                        );

                        file_count += 1;
                        if file_count % 512 == 0 {
                            observer.set_extracting_subtree(file_count);
                        }
                    }
                }
            }
        }

        observer.set_extracting_subtree(file_count);
        Ok(ScanOutput {
            entries: snapshot,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scanner::ntfs::record_parser::{MftLinkSet, MftNameLink};
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    fn link_set(items: Vec<(u64, &str)>) -> MftLinkSet {
        let mut set = MftLinkSet::new();
        for (parent_id, name) in items {
            set.insert(MftNameLink {
                parent_id,
                name: name.into(),
                namespace: 1,
            });
        }
        set
    }

    #[test]
    fn test_extract_subtree_with_pruning_and_hard_links() {
        let frags = vec![
            MftRecordFragment {
                record_id: 10,
                is_extension: false,
                links: link_set(vec![(5, "src")]),
                size: 0,
                has_data_attr: false,
                modified_timestamp: 0,
                is_dir: true,
                is_reparse_point: false,
            },
            MftRecordFragment {
                record_id: 11,
                is_extension: false,
                links: link_set(vec![(10, "main.rs"), (5, "main_hardlink.rs")]),
                size: 500,
                has_data_attr: true,
                modified_timestamp: 12345,
                is_dir: false,
                is_reparse_point: false,
            },
            MftRecordFragment {
                record_id: 12,
                is_extension: false,
                links: link_set(vec![(5, "build")]),
                size: 0,
                has_data_attr: false,
                modified_timestamp: 0,
                is_dir: true,
                is_reparse_point: false,
            },
            MftRecordFragment {
                record_id: 13,
                is_extension: false,
                links: link_set(vec![(5, "symlink_dir")]),
                size: 0,
                has_data_attr: false,
                modified_timestamp: 0,
                is_dir: true,
                is_reparse_point: true,
            },
        ];

        let index = MftVolumeIndex::try_build('C', None, frags, || false).expect("Build index");
        let policy = ScanPolicy::new(true);
        let observer = ScanObserver::new(Arc::new(AtomicBool::new(false)), "TEST");

        let output = index
            .extract_subtree(5, ScanSide::A, &policy, &observer)
            .expect("Extract subtree");

        assert!(output.entries.contains_key("src"));
        assert!(output.entries.contains_key("src/main.rs"));
        assert!(output.entries.contains_key("main_hardlink.rs"));
        assert!(!output.entries.contains_key("build"));
        assert!(!output.entries.contains_key("symlink_dir"));
        assert_eq!(output.warnings.len(), 1);
        assert_eq!(output.warnings[0].kind, ScanWarningKind::ReparsePointSkipped);
    }

    #[test]
    fn test_try_build_respects_cancellation() {
        let frags = vec![MftRecordFragment {
            record_id: 10,
            is_extension: false,
            links: link_set(vec![(5, "src")]),
            size: 0,
            has_data_attr: false,
            modified_timestamp: 0,
            is_dir: true,
            is_reparse_point: false,
        }];
        let res = MftVolumeIndex::try_build('C', None, frags, || true);
        assert!(matches!(res, Err(AppError::ScanCancelled)));
    }
}
