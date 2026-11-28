import { listen, UnlistenFn } from '@tauri-apps/api/event';
import { CompareProgressPayload, SyncProgressPayload } from '../types';

export class EventListenerService {
  static async onCompareProgress(
    callback: (payload: CompareProgressPayload) => void
  ): Promise<UnlistenFn> {
    return listen<CompareProgressPayload>('compare-progress', (event) => {
      callback(event.payload);
    });
  }

  static async onSyncProgress(
    callback: (payload: SyncProgressPayload) => void
  ): Promise<UnlistenFn> {
    return listen<SyncProgressPayload>('sync-progress', (event) => {
      callback(event.payload);
    });
  }
}
