import React from 'react';
import {
  Shield,
  ShieldAlert,
  Filter,
  Sparkles,
  ArrowRightToLine,
  ArrowLeftToLine,
  RotateCcw,
  Zap,
  Fingerprint,
} from 'lucide-react';
import { Tooltip } from '../../../components/common/Tooltip';
import { CompareMode } from '../../../types';

interface PresetActionsProps {
  pruneIgnored: boolean;
  onTogglePrune: () => void;
  compareMode: CompareMode;
  onToggleCompareMode: () => void;
  entriesCount: number;
  onlyDiffs: boolean;
  onToggleOnlyDiffs: () => void;
  onApplyPresetNewer: () => void;
  onApplyPresetMirrorAtoB: () => void;
  onApplyPresetMirrorBtoA: () => void;
  onResetActions: () => void;
  isExecuting: boolean;
  isLoading: boolean;
  pendingActionsCount: number;
}

export const PresetActions: React.FC<PresetActionsProps> = ({
  pruneIgnored,
  onTogglePrune,
  compareMode,
  onToggleCompareMode,
  entriesCount,
  onlyDiffs,
  onToggleOnlyDiffs,
  onApplyPresetNewer,
  onApplyPresetMirrorAtoB,
  onApplyPresetMirrorBtoA,
  onResetActions,
  isExecuting,
  isLoading,
  pendingActionsCount,
}) => {
  const isStrict = compareMode === 'ContentStrict';

  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: '4px' }}>
      {/* Compare Mode Toggle (MetadataFast vs ContentStrict) */}
      <Tooltip
        content={
          isStrict
            ? 'Mode: Strict Content Verify (Byte / BLAKE3 check on same-size files)'
            : 'Mode: Fast Metadata (Size + Modified Time)'
        }
        position="bottom"
      >
        <button
          onClick={onToggleCompareMode}
          disabled={isExecuting}
          style={{
            display: 'inline-flex',
            alignItems: 'center',
            gap: '4px',
            height: '26px',
            padding: '0 8px',
            borderRadius: '6px',
            border: '1px solid var(--border-subtle)',
            background: isStrict
              ? 'var(--status-info-light)'
              : 'var(--bg-base)',
            color: isStrict ? 'var(--status-info)' : 'var(--text-secondary)',
            fontSize: '11px',
            fontWeight: 600,
            cursor: isExecuting ? 'not-allowed' : 'pointer',
          }}
        >
          {isStrict ? <Fingerprint size={13} /> : <Zap size={13} />}
          <span>{isStrict ? 'Strict' : 'Fast'}</span>
        </button>
      </Tooltip>

      {/* Smart Pruning Toggle */}
      <Tooltip
        content={
          pruneIgnored
            ? 'Smart Prune: ON (Skips node_modules/target/git)'
            : 'Smart Prune: OFF (Scan all files)'
        }
        position="bottom"
      >
        <button
          className="icon-btn"
          onClick={onTogglePrune}
          disabled={isExecuting}
          style={{ color: pruneIgnored ? 'var(--status-success)' : 'var(--status-warning)' }}
        >
          {pruneIgnored ? <Shield size={14} /> : <ShieldAlert size={14} />}
        </button>
      </Tooltip>

      {entriesCount > 0 && (
        <>
          <Tooltip content={onlyDiffs ? 'Show All Items' : 'Show Only Differences'} position="bottom">
            <button
              className="icon-btn"
              onClick={onToggleOnlyDiffs}
              style={{ color: onlyDiffs ? 'var(--status-info)' : 'var(--text-secondary)' }}
            >
              <Filter size={14} />
            </button>
          </Tooltip>

          <div
            style={{
              width: '1px',
              height: '18px',
              background: 'var(--border-default)',
              margin: '0 4px',
            }}
          />

          <Tooltip content="Sync Newer Files" position="bottom">
            <button
              className="icon-btn"
              onClick={onApplyPresetNewer}
              disabled={isExecuting || isLoading}
            >
              <Sparkles size={14} />
            </button>
          </Tooltip>

          <Tooltip content="Mirror A to B" position="bottom">
            <button
              className="icon-btn"
              onClick={onApplyPresetMirrorAtoB}
              disabled={isExecuting || isLoading}
            >
              <ArrowRightToLine size={14} />
            </button>
          </Tooltip>

          <Tooltip content="Mirror B to A" position="bottom">
            <button
              className="icon-btn"
              onClick={onApplyPresetMirrorBtoA}
              disabled={isExecuting || isLoading}
            >
              <ArrowLeftToLine size={14} />
            </button>
          </Tooltip>

          <Tooltip content="Reset All Actions" position="bottom">
            <button
              className="icon-btn"
              onClick={onResetActions}
              disabled={isExecuting || isLoading || pendingActionsCount === 0}
            >
              <RotateCcw size={14} />
            </button>
          </Tooltip>
        </>
      )}
    </div>
  );
};
