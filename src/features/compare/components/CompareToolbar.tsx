import React from 'react';
import { ArrowLeft, RefreshCw, X, Loader2, AlertTriangle } from 'lucide-react';
import { Tooltip } from '../../../components/common/Tooltip';
import { PresetActions } from './PresetActions';
import { CompareMode } from '../../../types';

interface CompareToolbarProps {
  onBack: () => void;
  dirA: string | null;
  dirB: string | null;
  isLoading: boolean;
  isVerifying: boolean;
  isExecuting: boolean;
  entriesCount: number;
  stats: {
    diffCount: number;
    onlyACount: number;
    onlyBCount: number;
    modifiedCount: number;
    conflictCount: number;
  };
  verifiedFiles: number;
  warningsCount: number;
  onToggleWarnings: () => void;
  pruneIgnored: boolean;
  onTogglePrune: () => void;
  compareMode: CompareMode;
  onToggleCompareMode: () => void;
  onlyDiffs: boolean;
  onToggleOnlyDiffs: () => void;
  onApplyPresetNewer: () => void;
  onApplyPresetMirrorAtoB: () => void;
  onApplyPresetMirrorBtoA: () => void;
  onResetActions: () => void;
  pendingActionsCount: number;
  onRescan: () => void;
  onCancelScan: () => void;
}

export const CompareToolbar: React.FC<CompareToolbarProps> = React.memo(({
  onBack,
  dirA,
  dirB,
  isLoading,
  isVerifying,
  isExecuting,
  entriesCount,
  stats,
  verifiedFiles,
  warningsCount,
  onToggleWarnings,
  pruneIgnored,
  onTogglePrune,
  compareMode,
  onToggleCompareMode,
  onlyDiffs,
  onToggleOnlyDiffs,
  onApplyPresetNewer,
  onApplyPresetMirrorAtoB,
  onApplyPresetMirrorBtoA,
  onResetActions,
  pendingActionsCount,
  onRescan,
  onCancelScan,
}) => {
  return (
    <div
      style={{
        height: '44px',
        padding: '0 12px',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        borderBottom: '1px solid var(--border-subtle)',
        background: 'var(--bg-surface)',
        gap: '8px',
        flexShrink: 0,
      }}
    >
      {/* Left: Navigation, Status Badge & Summary */}
      <div style={{ display: 'flex', alignItems: 'center', gap: '6px', minWidth: 0 }}>
        <Tooltip content="Back to Portal" position="bottom">
          <button className="icon-btn" onClick={onBack}>
            <ArrowLeft size={15} />
          </button>
        </Tooltip>

        {dirA && dirB && (
          <Tooltip content={isLoading ? 'Cancel Scan' : 'Rescan'} position="bottom">
            <button
              className="icon-btn"
              onClick={isLoading ? onCancelScan : onRescan}
              disabled={isExecuting}
              style={{ color: isLoading ? 'var(--status-danger)' : 'inherit' }}
            >
              {isLoading ? <X size={14} /> : <RefreshCw size={14} />}
            </button>
          </Tooltip>
        )}

        {/* Minimalist Live Scanning / Verifying Status Pill */}
        {isLoading && (
          <div
            style={{
              display: 'inline-flex',
              alignItems: 'center',
              gap: '6px',
              padding: '2px 8px',
              borderRadius: '12px',
              background: 'var(--status-info-light)',
              color: 'var(--status-info)',
              fontSize: '11px',
              fontWeight: 500,
              marginLeft: '4px',
            }}
          >
            <Loader2 size={12} className="animate-spin" />
            <span>
              {isVerifying
                ? 'Verifying file contents...'
                : 'Scanning directories...'}
            </span>
          </div>
        )}

        {/* Summary Badges (When scan is complete) */}
        {!isLoading && entriesCount > 0 && (
          <div style={{ display: 'flex', alignItems: 'center', gap: '6px', marginLeft: '6px' }}>
            <span
              style={{
                fontSize: '11px',
                fontWeight: 600,
                padding: '2px 8px',
                borderRadius: '100px',
                background:
                  stats.diffCount > 0
                    ? 'var(--status-warning-light)'
                    : 'var(--status-success-light)',
                color:
                  stats.diffCount > 0 ? 'var(--status-warning)' : 'var(--status-success)',
              }}
            >
              {stats.diffCount} diffs
            </span>
            <span
              style={{
                fontSize: '11px',
                padding: '2px 6px',
                borderRadius: '4px',
                background: 'var(--bg-surface-hover)',
                color: 'var(--text-secondary)',
              }}
            >
              +{stats.onlyACount} A
            </span>
            <span
              style={{
                fontSize: '11px',
                padding: '2px 6px',
                borderRadius: '4px',
                background: 'var(--bg-surface-hover)',
                color: 'var(--text-secondary)',
              }}
            >
              +{stats.onlyBCount} B
            </span>
            <span
              style={{
                fontSize: '11px',
                padding: '2px 6px',
                borderRadius: '4px',
                background: 'var(--bg-surface-hover)',
                color: 'var(--text-secondary)',
              }}
            >
              ~{stats.modifiedCount} mod
            </span>
            {compareMode === 'ContentStrict' && (
              <Tooltip content="Number of same-size file pairs verified byte-by-byte / BLAKE3" position="bottom">
                <span
                  style={{
                    fontSize: '11px',
                    fontWeight: 500,
                    padding: '2px 6px',
                    borderRadius: '4px',
                    background: 'var(--status-info-light)',
                    color: 'var(--status-info)',
                  }}
                >
                  {verifiedFiles.toLocaleString()} verified
                </span>
              </Tooltip>
            )}
            {stats.conflictCount > 0 && (
              <span
                style={{
                  fontSize: '11px',
                  fontWeight: 600,
                  padding: '2px 6px',
                  borderRadius: '4px',
                  background: 'var(--status-danger-light)',
                  color: 'var(--status-danger)',
                }}
              >
                !{stats.conflictCount} conflict
              </span>
            )}
            {warningsCount > 0 && (
              <Tooltip content="Inspect skipped paths and read warnings" position="bottom">
                <button
                  onClick={onToggleWarnings}
                  style={{
                    display: 'inline-flex',
                    alignItems: 'center',
                    gap: '4px',
                    fontSize: '11px',
                    fontWeight: 600,
                    padding: '2px 7px',
                    borderRadius: '4px',
                    border: 'none',
                    cursor: 'pointer',
                    background: 'var(--status-warning-light)',
                    color: 'var(--status-warning)',
                  }}
                >
                  <AlertTriangle size={11} />
                  <span>{warningsCount}</span>
                </button>
              </Tooltip>
            )}
          </div>
        )}
      </div>

      {/* Right: Compare Mode, Prune Toggle, Filter & Batch Presets */}
      <PresetActions
        pruneIgnored={pruneIgnored}
        onTogglePrune={onTogglePrune}
        compareMode={compareMode}
        onToggleCompareMode={onToggleCompareMode}
        entriesCount={entriesCount}
        onlyDiffs={onlyDiffs}
        onToggleOnlyDiffs={onToggleOnlyDiffs}
        onApplyPresetNewer={onApplyPresetNewer}
        onApplyPresetMirrorAtoB={onApplyPresetMirrorAtoB}
        onApplyPresetMirrorBtoA={onApplyPresetMirrorBtoA}
        onResetActions={onResetActions}
        isExecuting={isExecuting}
        isLoading={isLoading}
        pendingActionsCount={pendingActionsCount}
      />
    </div>
  );
});
