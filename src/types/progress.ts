export type SideStage =
  | { kind: 'Initializing' }
  | { kind: 'ReadingMftBlocks'; data: { completed_blocks: number; total_blocks: number } }
  | { kind: 'BuildingIndex'; data: { records_parsed: number } }
  | { kind: 'ExtractingSubtree'; data: { files_indexed: number } }
  | { kind: 'WalkingDirectories'; data: { completed_dirs: number; total_dirs: number; files_scanned: number; current_dir: string } }
  | {
      kind: 'VerifyingContent';
      data: {
        strategy: string;
        completed_files: number;
        total_files: number;
        completed_bytes: number;
        total_bytes: number;
        current_file: string;
      };
    }
  | { kind: 'Completed'; data: { total_files: number } }
  | { kind: 'Cancelled' }
  | { kind: 'Failed'; data: { error: string } };

export interface SideProgress {
  engine: string;
  is_hdd: boolean;
  percent: number;
  stage: SideStage;
}

export interface CompareProgressPayload {
  request_id: number;
  side_a: SideProgress;
  side_b: SideProgress;
}

export interface SyncProgressPayload {
  current: number;
  total: number;
  current_file: string;
}
