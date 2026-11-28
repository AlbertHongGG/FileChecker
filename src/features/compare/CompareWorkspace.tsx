import { useCallback, useMemo, useState } from 'react';
import { AlertTriangle, X } from 'lucide-react';
import { useDirectoryScan } from './hooks/useDirectoryScan';
import { useSyncPlanner } from './hooks/useSyncPlanner';
import { useTreeHierarchy } from './hooks/useTreeHierarchy';
import { useVirtualScroll } from './hooks/useVirtualScroll';
import { useFileDiff } from '../diff/hooks/useFileDiff';
import { CompareToolbar } from './components/CompareToolbar';
import { WorkspaceHeaderRow } from './components/DirectorySelector';
import { SplitPaneStage } from './components/SplitPaneStage';
import { DualTreeVirtualList } from './components/tree/DualTreeVirtualList';
import { ExecutionBar } from './components/ExecutionBar';
import { DiffDrawer } from '../diff/components/DiffDrawer';
import { collectSubtreeDescendants } from './utils/subtreeQuery';
import { computeActiveDirectoryActions } from './utils/subtreeStateAggregator';

interface CompareWorkspaceProps {
  onBack: () => void;
}

export default function CompareWorkspace({ onBack }: CompareWorkspaceProps) {
  const [showWarnings, setShowWarnings] = useState(false);

  // 1. Directory scan lifecycle
  const {
    dirA,
    dirB,
    selectDirA,
    selectDirB,
    isLoading,
    compareProgress,
    pruneIgnored,
    setPruneIgnored,
    compareMode,
    setCompareMode,
    entries,
    warnings,
    verifiedFiles,
    scanVersion,
    applySyncPatch,
    runCompare,
    cancelScan,
  } = useDirectoryScan();

  // 2. Action planning & sync execution
  const {
    actionMap,
    setAction,
    setDirectoryAction,
    applyPresetNewer,
    applyPresetMirrorAtoB,
    applyPresetMirrorBtoA,
    resetActions,
    stats,
    pendingActionsCount,
    isExecuting,
    syncProgress,
    execute,
  } = useSyncPlanner(entries, scanVersion);

  // 3. Tree hierarchy & filtering
  const {
    tree,
    rows,
    toggleExpand,
    onlyDiffs,
    setOnlyDiffs,
  } = useTreeHierarchy(entries, scanVersion);

  // Memoize precomputed directory action states (single Bottom-Up traversal O(N))
  const activeDirectoryActions = useMemo(
    () => computeActiveDirectoryActions(tree, actionMap),
    [tree, actionMap]
  );

  // 4. Virtual list rendering slice
  const {
    scrollContainerRef,
    handleScroll,
    visibleRows,
    totalHeight,
    paddingTop,
  } = useVirtualScroll(rows);

  // 5. File pair diff viewer drawer
  const {
    diffSession,
    isLoadingDiff,
    openDiff,
    selectDiffFile,
    closeDiff,
  } = useFileDiff(dirA, dirB);

  const handleBack = useCallback(async () => {
    await cancelScan();
    onBack();
  }, [cancelScan, onBack]);

  const handleExecute = useCallback(() => {
    if (!dirA || !dirB) return;
    execute(dirA, dirB, applySyncPatch);
  }, [dirA, dirB, execute, applySyncPatch]);

  const handleToggleCompareMode = useCallback(() => {
    setCompareMode((prev) =>
      prev === 'MetadataFast' ? 'ContentStrict' : 'MetadataFast'
    );
  }, [setCompareMode]);

  const dirNameA = dirA ? dirA.split(/[\\/]/).filter(Boolean).pop() || dirA : '';
  const dirNameB = dirB ? dirB.split(/[\\/]/).filter(Boolean).pop() || dirB : '';

  const isVerifying = Boolean(
    compareProgress &&
      (compareProgress.side_a.stage.kind === 'VerifyingContent' ||
        compareProgress.side_b.stage.kind === 'VerifyingContent')
  );

  // Only expand to 3-column with Action when comparison is ready and tree can be rendered
  const isTreeReady = Boolean(dirA && dirB && !isLoading && entries.length > 0);

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        height: '100%',
        width: '100%',
        position: 'relative',
        background: 'var(--bg-base)',
      }}
    >
      {/* 1. Top Global Navigation & Action Toolbar */}
      <CompareToolbar
        onBack={handleBack}
        dirA={dirA}
        dirB={dirB}
        isLoading={isLoading}
        isVerifying={isVerifying}
        isExecuting={isExecuting}
        entriesCount={entries.length}
        stats={stats}
        verifiedFiles={verifiedFiles}
        warningsCount={warnings.length}
        onToggleWarnings={() => setShowWarnings((v) => !v)}
        pruneIgnored={pruneIgnored}
        onTogglePrune={() => setPruneIgnored(!pruneIgnored)}
        compareMode={compareMode}
        onToggleCompareMode={handleToggleCompareMode}
        onlyDiffs={onlyDiffs}
        onToggleOnlyDiffs={() => setOnlyDiffs(!onlyDiffs)}
        onApplyPresetNewer={applyPresetNewer}
        onApplyPresetMirrorAtoB={applyPresetMirrorAtoB}
        onApplyPresetMirrorBtoA={applyPresetMirrorBtoA}
        onResetActions={resetActions}
        pendingActionsCount={pendingActionsCount}
        onRescan={runCompare}
        onCancelScan={cancelScan}
      />

      {/* 2. Dynamic Header: 2-Column during Selection/Scan, expands to 3-Column on Tree Ready */}
      <WorkspaceHeaderRow
        dirA={dirA}
        dirB={dirB}
        showActionColumn={isTreeReady}
        isLoading={isLoading}
        isExecuting={isExecuting}
        onSelectDirA={selectDirA}
        onSelectDirB={selectDirB}
      />

      {/* 3. Main Stage Area: 2-Column SplitPaneStage vs 3-Column DualTreeVirtualList */}
      <div style={{ display: 'flex', flex: 1, overflow: 'hidden', position: 'relative' }}>
        {!isTreeReady ? (
          <SplitPaneStage
            dirA={dirA}
            dirB={dirB}
            isLoading={isLoading}
            compareProgress={compareProgress}
            onSelectDirA={selectDirA}
            onSelectDirB={selectDirB}
          />
        ) : (
          <DualTreeVirtualList
            scrollContainerRef={scrollContainerRef}
            onScroll={handleScroll}
            onlyDiffs={onlyDiffs}
            rowsCount={rows.length}
            visibleRows={visibleRows}
            totalHeight={totalHeight}
            paddingTop={paddingTop}
            actionMap={actionMap}
            activeDirectoryActions={activeDirectoryActions}
            onToggleExpand={toggleExpand}
            onSetAction={setAction}
            onSetDirectoryAction={(node, actionType) => {
              const descendants = collectSubtreeDescendants(node);
              setDirectoryAction(descendants, actionType);
            }}
            onOpenDiff={openDiff}
          />
        )}

        {/* Warnings Inspector Drawer */}
        {showWarnings && warnings.length > 0 && (
          <div
            style={{
              position: 'absolute',
              top: 0,
              right: 0,
              bottom: 0,
              width: '420px',
              maxWidth: '90%',
              background: 'var(--bg-surface)',
              borderLeft: '1px solid var(--border-default)',
              boxShadow: '-4px 0 20px rgba(0, 0, 0, 0.25)',
              display: 'flex',
              flexDirection: 'column',
              zIndex: 40,
            }}
          >
            <div
              style={{
                padding: '10px 14px',
                borderBottom: '1px solid var(--border-subtle)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
              }}
            >
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: '6px',
                  fontSize: '12px',
                  fontWeight: 600,
                  color: 'var(--status-warning)',
                }}
              >
                <AlertTriangle size={14} />
                <span>Scan & Verify Warnings ({warnings.length})</span>
              </div>
              <button
                className="icon-btn"
                onClick={() => setShowWarnings(false)}
                title="Close warnings"
              >
                <X size={14} />
              </button>
            </div>
            <div style={{ flex: 1, overflowY: 'auto', padding: '10px 12px', display: 'flex', flexDirection: 'column', gap: '8px' }}>
              {warnings.map((w, idx) => (
                <div
                  key={`${w.side}-${w.relative_path}-${idx}`}
                  style={{
                    padding: '8px 10px',
                    borderRadius: '6px',
                    background: 'var(--bg-base)',
                    border: '1px solid var(--border-subtle)',
                    fontSize: '11px',
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', gap: '6px', marginBottom: '4px' }}>
                    <span
                      style={{
                        fontWeight: 600,
                        padding: '1px 5px',
                        borderRadius: '4px',
                        background: 'var(--status-warning-light)',
                        color: 'var(--status-warning)',
                      }}
                    >
                      Side {w.side}
                    </span>
                    <span style={{ color: 'var(--text-tertiary)', fontWeight: 500 }}>
                      {w.kind}
                    </span>
                  </div>
                  <div
                    style={{
                      color: 'var(--text-primary)',
                      fontFamily: 'monospace',
                      wordBreak: 'break-all',
                      marginBottom: '2px',
                    }}
                  >
                    {w.relative_path}
                  </div>
                  <div style={{ color: 'var(--text-tertiary)' }}>{w.message}</div>
                </div>
              ))}
            </div>
          </div>
        )}

        {/* Diff Drawer Modal */}
        {diffSession && (
          <DiffDrawer
            session={diffSession}
            isLoading={isLoadingDiff}
            dirNameA={dirNameA}
            dirNameB={dirNameB}
            onSelectFile={selectDiffFile}
            onClose={closeDiff}
          />
        )}
      </div>

      {/* 4. Floating Execution Bar */}
      <ExecutionBar
        pendingActionsCount={pendingActionsCount}
        isExecuting={isExecuting}
        syncProgress={syncProgress}
        onExecute={handleExecute}
      />
    </div>
  );
}
