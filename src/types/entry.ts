export type CompareMode = 'MetadataFast' | 'ContentStrict';

export interface CompareOptions {
  prune_ignored: boolean;
  compare_mode: CompareMode;
}

export type ScanSide = 'A' | 'B';

export type ScanWarningKind = 'AccessDenied' | 'ReadError' | 'ReparsePointSkipped';

export interface ScanWarning {
  side: ScanSide;
  relative_path: string;
  kind: ScanWarningKind;
  message: string;
}

export type DiffType = 'Identical' | 'OnlyInA' | 'OnlyInB' | 'TypeConflict' | 'Modified';

export interface DiffKind {
  type: DiffType;
  a_is_dir?: boolean;
  b_is_dir?: boolean;
  a_newer?: boolean;
  b_newer?: boolean;
  same_time?: boolean;
  content_mismatch?: boolean;
}

export interface FileMetadata {
  size: number;
  modified_timestamp: number;
  is_dir: boolean;
}

export interface UnifiedEntry {
  relative_path: string;
  name: string;
  is_dir: boolean;
  diff_kind: DiffKind;
  meta_a?: FileMetadata | null;
  meta_b?: FileMetadata | null;
}

export interface CompareResult {
  request_id: number;
  entries: UnifiedEntry[];
  warnings: ScanWarning[];
  compare_mode: CompareMode;
  verified_files: number;
}
