import { api, on, type SyncStatus } from './api';

// The state of the syncing with Google Drive, kept fresh from its first use.
let status = $state.raw<SyncStatus | null>(null);
let started = false;

export function syncStatus(): SyncStatus | null {
  if (!started) {
    started = true;
    on({ sync: (s) => (status = s) });
    void api.sync().then((s) => (status = s));
  }
  return status;
}
