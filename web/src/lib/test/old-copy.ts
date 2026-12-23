// The device's copy as versions 1 to 6 of it were laid out, for the tests
// of moving on from one.

import type { IDBPDatabase } from 'idb';

export function oldStores(db: IDBPDatabase<unknown>): void {
  db.createObjectStore('rows', { keyPath: 'key' });
  db.createObjectStore('outbox', { keyPath: 'n' });
  db.createObjectStore('agentEdits', { keyPath: 'key' });
  db.createObjectStore('meta');
}
