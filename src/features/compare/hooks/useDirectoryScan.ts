import { useState, useEffect, useCallback, useRef } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { TauriClient } from '../../../services/tauriClient';
import { EventListenerService } from '../../../services/eventListener';
import {
  CompareMode,
  CompareProgressPayload,
  ScanWarning,
  SyncTask,
  UnifiedEntry,
} from '../../../types';
import { useNotification } from '../../../contexts/NotificationContext';
import { applySyncTasksToEntries } from '../utils/treePatcher';

export function useDirectoryScan() {
  const [dirA, setDirA] = useState<string | null>(null);
  const [dirB, setDirB] = useState<string | null>(null);

  const [isLoading, setIsLoading] = useState(false);
  const [compareProgress, setCompareProgress] =
    useState<CompareProgressPayload | null>(null);
  const [pruneIgnored, setPruneIgnored] = useState(true);
  const [compareMode, setCompareMode] = useState<CompareMode>('MetadataFast');
  const [entries, setEntries] = useState<UnifiedEntry[]>([]);
  const [warnings, setWarnings] = useState<ScanWarning[]>([]);
  const [verifiedFiles, setVerifiedFiles] = useState(0);
  const [scanVersion, setScanVersion] = useState(0);

  // Monotonically increasing request ID to discard stale progress events & responses
  const activeRequestIdRef = useRef(0);

  const { addNotification } = useNotification();

  // Listen to compare-progress event and strictly filter by activeRequestIdRef
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    EventListenerService.onCompareProgress((payload) => {
      if (payload.request_id !== activeRequestIdRef.current) {
        return;
      }
      setCompareProgress(payload);
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const cancelScan = useCallback(async () => {
    activeRequestIdRef.current += 1;
    await TauriClient.cancelComparison();
    setIsLoading(false);
    setCompareProgress(null);
  }, []);

  const selectDirA = useCallback(async () => {
    try {
      const selected = await open({ directory: true, multiple: false });
      if (selected && typeof selected === 'string') {
        activeRequestIdRef.current += 1;
        await TauriClient.cancelComparison();
        setDirA(selected);
      }
    } catch (e) {
      console.error(e);
      addNotification('error', 'Selection Failed', 'Failed to pick directory A');
    }
  }, [addNotification]);

  const selectDirB = useCallback(async () => {
    try {
      const selected = await open({ directory: true, multiple: false });
      if (selected && typeof selected === 'string') {
        activeRequestIdRef.current += 1;
        await TauriClient.cancelComparison();
        setDirB(selected);
      }
    } catch (e) {
      console.error(e);
      addNotification('error', 'Selection Failed', 'Failed to pick directory B');
    }
  }, [addNotification]);

  const runCompare = useCallback(async () => {
    if (!dirA || !dirB) return;

    const requestId = ++activeRequestIdRef.current;

    setEntries([]);
    setWarnings([]);
    setVerifiedFiles(0);
    setIsLoading(true);
    setCompareProgress({
      request_id: requestId,
      side_a: {
        engine: 'Preparing...',
        is_hdd: false,
        percent: 0,
        stage: { kind: 'Initializing' },
      },
      side_b: {
        engine: 'Preparing...',
        is_hdd: false,
        percent: 0,
        stage: { kind: 'Initializing' },
      },
    });

    try {
      const result = await TauriClient.compareDirectories(dirA, dirB, requestId, {
        prune_ignored: pruneIgnored,
        compare_mode: compareMode,
      });

      if (activeRequestIdRef.current !== requestId) {
        return;
      }

      setEntries(result.entries);
      setWarnings(result.warnings);
      setVerifiedFiles(result.verified_files);
      setScanVersion((v) => v + 1);
    } catch (err) {
      if (activeRequestIdRef.current !== requestId) {
        return;
      }
      const msg = String(err);
      if (!msg.includes('cancelled')) {
        console.error(err);
        addNotification('error', 'Comparison Failed', msg);
      }
    } finally {
      if (activeRequestIdRef.current === requestId) {
        setIsLoading(false);
        setCompareProgress(null);
      }
    }
  }, [dirA, dirB, pruneIgnored, compareMode, addNotification]);

  useEffect(() => {
    if (dirA && dirB) {
      runCompare();
    }
  }, [dirA, dirB, runCompare]);

  const applySyncPatch = useCallback((tasks: SyncTask[]) => {
    if (tasks.length === 0) return;
    setEntries((prevEntries) => applySyncTasksToEntries(prevEntries, tasks));
  }, []);

  return {
    dirA,
    dirB,
    setDirA,
    setDirB,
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
    setEntries,
    scanVersion,
    applySyncPatch,
    runCompare,
    cancelScan,
  };
}
