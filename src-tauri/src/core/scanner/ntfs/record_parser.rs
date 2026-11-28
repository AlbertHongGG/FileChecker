const FILE_ATTRIBUTE_REPARSE_POINT_FLAG: u32 = 0x0000_0400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MftNameLink {
    pub parent_id: u64,
    pub name: Box<str>,
    pub namespace: u8,
}

/// Inline-first link storage: 99.99% of NTFS files have a single non-DOS name and
/// require ZERO Vec allocations. Only files with multiple distinct hard links lazily
/// allocate `extras`.
#[derive(Debug, Clone, Default)]
pub struct MftLinkSet {
    primary: Option<MftNameLink>,
    extras: Option<Box<Vec<MftNameLink>>>,
}

impl MftLinkSet {
    #[inline]
    pub fn new() -> Self {
        Self {
            primary: None,
            extras: None,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.primary.is_none()
    }

    /// Fast pre-check before UTF-16 decoding: returns true if this DOS 8.3 short name
    /// can be skipped without allocating a String because a non-DOS name already exists
    /// under the same `parent_id`.
    #[inline]
    pub fn should_skip_dos(&self, parent_id: u64) -> bool {
        if let Some(p) = &self.primary {
            if p.parent_id == parent_id && p.namespace != 2 {
                return true;
            }
        }
        if let Some(extras) = &self.extras {
            for e in extras.iter() {
                if e.parent_id == parent_id && e.namespace != 2 {
                    return true;
                }
            }
        }
        false
    }

    /// Inserts a link while deduplicating DOS 8.3 short names (namespace == 2) in-place
    /// and preserving all distinct hard links.
    pub fn insert(&mut self, link: MftNameLink) {
        if link.name.is_empty() || &*link.name == "." || &*link.name == ".." {
            return;
        }

        match &mut self.primary {
            None => {
                self.primary = Some(link);
            }
            Some(p) => {
                if p.parent_id == link.parent_id {
                    if p.namespace == 2 && link.namespace != 2 {
                        *p = link;
                        return;
                    }
                    if p.namespace != 2 && link.namespace == 2 {
                        return;
                    }
                    if p.name == link.name {
                        return;
                    }
                }

                if let Some(extras) = &mut self.extras {
                    for e in extras.iter_mut() {
                        if e.parent_id == link.parent_id {
                            if e.namespace == 2 && link.namespace != 2 {
                                *e = link;
                                return;
                            }
                            if e.namespace != 2 && link.namespace == 2 {
                                return;
                            }
                            if e.name == link.name {
                                return;
                            }
                        }
                    }
                    extras.push(link);
                } else {
                    self.extras = Some(Box::new(vec![link]));
                }
            }
        }
    }

    pub fn merge_from(&mut self, other: MftLinkSet) {
        if let Some(p) = other.primary {
            self.insert(p);
        }
        if let Some(extras) = other.extras {
            for link in *extras {
                self.insert(link);
            }
        }
    }

    #[inline]
    pub fn get(&self, idx: usize) -> Option<&MftNameLink> {
        if idx == 0 {
            self.primary.as_ref()
        } else {
            self.extras.as_deref().and_then(|v| v.get(idx - 1))
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        let p = usize::from(self.primary.is_some());
        let e = self.extras.as_deref().map_or(0, Vec::len);
        p + e
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = &MftNameLink> {
        self.primary
            .iter()
            .chain(self.extras.as_deref().into_iter().flat_map(|v| v.iter()))
    }
}

#[derive(Debug, Clone)]
pub struct MftNode {
    pub record_id: u64,
    pub links: MftLinkSet,
    pub size: u64,
    pub modified_timestamp: u64,
    pub is_dir: bool,
    pub is_reparse_point: bool,
}

#[derive(Debug, Clone)]
pub struct MftRecordFragment {
    pub record_id: u64,
    pub is_extension: bool,
    pub links: MftLinkSet,
    pub size: u64,
    pub has_data_attr: bool,
    pub modified_timestamp: u64,
    pub is_dir: bool,
    pub is_reparse_point: bool,
}

impl MftRecordFragment {
    /// Merge an extension fragment into the base record fragment.
    pub fn merge_from(&mut self, other: MftRecordFragment) {
        self.links.merge_from(other.links);

        if other.has_data_attr {
            self.size = other.size;
            self.has_data_attr = true;
        } else if self.size == 0 && other.size > 0 {
            self.size = other.size;
        }

        if other.modified_timestamp > 0 {
            self.modified_timestamp = other.modified_timestamp;
        }

        if other.is_dir {
            self.is_dir = true;
        }

        if other.is_reparse_point {
            self.is_reparse_point = true;
        }
    }

    /// Zero-allocation conversion into final MftNode.
    #[inline]
    pub fn into_node(self) -> Option<MftNode> {
        if self.links.is_empty() {
            return None;
        }

        Some(MftNode {
            record_id: self.record_id,
            links: self.links,
            size: if self.is_dir { 0 } else { self.size },
            modified_timestamp: self.modified_timestamp,
            is_dir: self.is_dir,
            is_reparse_point: self.is_reparse_point,
        })
    }
}

pub fn apply_usa_fixup(rec: &mut [u8]) -> bool {
    if rec.len() < 1024 || &rec[0..4] != b"FILE" {
        return false;
    }

    let usa_offset = u16::from_le_bytes(rec[4..6].try_into().unwrap()) as usize;
    let usa_size = u16::from_le_bytes(rec[6..8].try_into().unwrap()) as usize;

    if usa_offset + (usa_size * 2) <= 1024 && usa_size >= 2 {
        let update_seq = u16::from_le_bytes(rec[usa_offset..usa_offset + 2].try_into().unwrap());
        for i in 1..usa_size {
            let sector_end = i * 512 - 2;
            if sector_end + 2 <= 1024 {
                let disk_seq =
                    u16::from_le_bytes(rec[sector_end..sector_end + 2].try_into().unwrap());
                if disk_seq == update_seq {
                    let b0 = rec[usa_offset + i * 2];
                    let b1 = rec[usa_offset + i * 2 + 1];
                    rec[sector_end] = b0;
                    rec[sector_end + 1] = b1;
                }
            }
        }
        true
    } else {
        false
    }
}

pub struct MftRecordParser;

impl MftRecordParser {
    #[inline]
    pub fn parse_record_fragment(record_bytes: &[u8], slot_id: u64) -> Option<MftRecordFragment> {
        if record_bytes.len() < 1024 || &record_bytes[0..4] != b"FILE" {
            return None;
        }

        // Fast rejection: check in-use flag (bit 0)
        let flags = u16::from_le_bytes(record_bytes[22..24].try_into().unwrap());
        if (flags & 0x0001) == 0 {
            return None; // Inactive or deleted record
        }
        let is_dir = (flags & 0x0002) != 0;

        // Apply USA Fixup onto stack buffer
        let mut rec = [0u8; 1024];
        rec.copy_from_slice(&record_bytes[..1024]);
        if !apply_usa_fixup(&mut rec) {
            return None;
        }

        // Check if this record is an extension record (BaseFileRecordSegment != 0)
        let base_ref =
            u64::from_le_bytes(rec[32..40].try_into().unwrap()) & 0x0000_FFFF_FFFF_FFFF;
        let is_extension = base_ref != 0;
        let record_id = if is_extension { base_ref } else { slot_id };

        let first_attr_offset = u16::from_le_bytes(rec[20..22].try_into().unwrap()) as usize;
        let mut cur = first_attr_offset;
        let mut modified_timestamp = 0u64;
        let mut file_size = 0u64;
        let mut has_data_attr = false;
        let mut is_reparse_point = false;
        let mut links = MftLinkSet::new();

        while cur + 8 <= 1024 {
            let attr_type = u32::from_le_bytes(rec[cur..cur + 4].try_into().unwrap());
            if attr_type == 0xFFFF_FFFF || attr_type == 0 {
                break;
            }
            let attr_len = u32::from_le_bytes(rec[cur + 4..cur + 8].try_into().unwrap()) as usize;
            if attr_len == 0 || cur + attr_len > 1024 {
                break;
            }

            let non_resident = rec[cur + 8];

            if attr_type == 0x10 && non_resident == 0 {
                // $STANDARD_INFORMATION: extract Last Modified Time & File Attributes
                let val_offset =
                    u16::from_le_bytes(rec[cur + 20..cur + 22].try_into().unwrap()) as usize;
                let val_start = cur + val_offset;
                if val_start + 16 <= cur + attr_len {
                    let ft =
                        u64::from_le_bytes(rec[val_start + 8..val_start + 16].try_into().unwrap());
                    if ft >= 116_444_736_000_000_000 {
                        modified_timestamp = (ft - 116_444_736_000_000_000) / 10_000;
                    }
                }
                if val_start + 36 <= cur + attr_len {
                    let file_attrs = u32::from_le_bytes(
                        rec[val_start + 32..val_start + 36].try_into().unwrap(),
                    );
                    if (file_attrs & FILE_ATTRIBUTE_REPARSE_POINT_FLAG) != 0 {
                        is_reparse_point = true;
                    }
                }
            } else if attr_type == 0x30 && non_resident == 0 {
                // $FILE_NAME (a file with hard links has multiple $FILE_NAME attributes)
                let val_offset =
                    u16::from_le_bytes(rec[cur + 20..cur + 22].try_into().unwrap()) as usize;
                let val_start = cur + val_offset;
                if val_start + 66 <= cur + attr_len {
                    let p_frn = u64::from_le_bytes(rec[val_start..val_start + 8].try_into().unwrap())
                        & 0x0000_FFFF_FFFF_FFFF;
                    let fn_flags = u32::from_le_bytes(
                        rec[val_start + 56..val_start + 60].try_into().unwrap(),
                    );
                    if (fn_flags & FILE_ATTRIBUTE_REPARSE_POINT_FLAG) != 0 {
                        is_reparse_point = true;
                    }

                    let n_len = rec[val_start + 64] as usize;
                    let ns = rec[val_start + 65];

                    // Fallback size from $FILE_NAME if $DATA not encountered yet
                    if !has_data_attr && !is_dir {
                        file_size = u64::from_le_bytes(
                            rec[val_start + 48..val_start + 56].try_into().unwrap(),
                        );
                    }

                    // Zero-allocation fast-skip for redundant DOS 8.3 short names
                    if !(ns == 2 && links.should_skip_dos(p_frn))
                        && val_start + 66 + (n_len * 2) <= cur + attr_len
                    {
                        let utf16_slice: &[u16] = unsafe {
                            std::slice::from_raw_parts(
                                rec[val_start + 66..].as_ptr() as *const u16,
                                n_len,
                            )
                        };
                        let parsed_name = String::from_utf16_lossy(utf16_slice);
                        links.insert(MftNameLink {
                            parent_id: p_frn,
                            name: parsed_name.into_boxed_str(),
                            namespace: ns,
                        });
                    }
                }
            } else if attr_type == 0x80 && !is_dir {
                // $DATA: extract file size
                let name_len = rec[cur + 9];
                if name_len == 0 {
                    // Default unnamed stream
                    if non_resident == 0 {
                        let val_len =
                            u32::from_le_bytes(rec[cur + 16..cur + 20].try_into().unwrap());
                        file_size = val_len as u64;
                        has_data_attr = true;
                    } else if cur + 56 <= 1024 {
                        file_size =
                            u64::from_le_bytes(rec[cur + 48..cur + 56].try_into().unwrap());
                        has_data_attr = true;
                    }
                }
            } else if attr_type == 0xC0 {
                // $REPARSE_POINT attribute explicitly present
                is_reparse_point = true;
            }

            cur += attr_len;
        }

        Some(MftRecordFragment {
            record_id,
            is_extension,
            links,
            size: file_size,
            has_data_attr,
            modified_timestamp,
            is_dir,
            is_reparse_point,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_invalid_or_inactive_record() {
        let empty = [0u8; 1024];
        assert!(MftRecordParser::parse_record_fragment(&empty, 100).is_none());

        let mut inactive = [0u8; 1024];
        inactive[0..4].copy_from_slice(b"FILE");
        inactive[22..24].copy_from_slice(&0u16.to_le_bytes()); // Inactive
        assert!(MftRecordParser::parse_record_fragment(&inactive, 100).is_none());
    }

    #[test]
    fn test_link_set_inline_zero_alloc_dos_replacement() {
        let mut set = MftLinkSet::new();
        set.insert(MftNameLink {
            parent_id: 5,
            name: "LONGFI~1.TXT".into(),
            namespace: 2, // DOS 8.3
        });
        assert!(set.extras.is_none());

        set.insert(MftNameLink {
            parent_id: 5,
            name: "LongFileName.txt".into(),
            namespace: 1, // Win32
        });
        // Must replace primary in-place without allocating extras
        assert!(set.extras.is_none());
        assert_eq!(set.len(), 1);
        assert_eq!(&*set.get(0).unwrap().name, "LongFileName.txt");
        assert!(set.should_skip_dos(5));
    }

    #[test]
    fn test_merge_extension_record_overwrites_dos_name_and_preserves_hard_links() {
        let mut base_links = MftLinkSet::new();
        base_links.insert(MftNameLink {
            parent_id: 5,
            name: "SYSTEM~2.INT".into(),
            namespace: 2, // DOS 8.3
        });
        base_links.insert(MftNameLink {
            parent_id: 20,
            name: "hardlink_copy.bin".into(),
            namespace: 1, // Win32 hard link in another folder
        });

        let mut base = MftRecordFragment {
            record_id: 100,
            is_extension: false,
            links: base_links,
            size: 1024,
            has_data_attr: true,
            modified_timestamp: 1000,
            is_dir: false,
            is_reparse_point: false,
        };

        let mut ext_links = MftLinkSet::new();
        ext_links.insert(MftNameLink {
            parent_id: 5,
            name: "System.Runtime.InteropServices".into(),
            namespace: 1, // Win32
        });

        let ext = MftRecordFragment {
            record_id: 100,
            is_extension: true,
            links: ext_links,
            size: 0,
            has_data_attr: false,
            modified_timestamp: 2000,
            is_dir: false,
            is_reparse_point: false,
        };

        base.merge_from(ext);
        let node = base.into_node().expect("Must produce valid MftNode");
        assert_eq!(node.links.len(), 2);
        assert!(node
            .links
            .iter()
            .any(|l| l.parent_id == 5 && &*l.name == "System.Runtime.InteropServices"));
        assert!(node
            .links
            .iter()
            .any(|l| l.parent_id == 20 && &*l.name == "hardlink_copy.bin"));
        assert!(!node.links.iter().any(|l| &*l.name == "SYSTEM~2.INT"));
    }
}
