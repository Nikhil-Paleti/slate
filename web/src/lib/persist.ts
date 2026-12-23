// The device's copy of slate, kept in IndexedDB so the app opens instantly
// and works offline. `MemoryStore` keeps nothing on the device, for the
// online-only mode and for tests.

import { openDB, deleteDB, type IDBPDatabase, type IDBPTransaction } from 'idb';
import type { FileStore, KeptFile } from './pictures.svelte';
import type { Change, Entity, Row } from './types';
import { upgradeOutbox, type OldRow } from './upgrade';

/** A row plus the clock that set each of its fields. */
export interface RowRecord {
  key: string;
  entity: Entity;
  row: Row;
  hlc: Record<string, string>;
  /**
   * Fields put back after the server refused this device's changes, each
   * with the clocks of the refused changes. Saving lays them over the saved
   * copy even though their clock is older, if the saved clock is one of
   * those, so not when a newer change to the field was saved since. Not
   * kept itself.
   */
  undo?: Record<string, string[]>;
}

/** A local change waiting to be pushed. */
export interface OutboxItem extends Change {
  n: number;
  /**
   * The field before this change, so a refused change can be put back by
   * itself: the value and its clock, or a null clock if the field had none
   * (it gets a blank row's value). Missing on changes saved by older apps.
   */
  prev?: { value: unknown; hlc: string | null };
}

/** A change an agent made, kept for the task's history. */
export interface AgentEdit {
  /** entity/id/field: one per field, the newest. Making the row is entity/id/made. */
  key: string;
  entity: Entity;
  id: string;
  field: string;
  agent: string;
  value: unknown;
  /** The value before, if this device had one. */
  prev: unknown;
  hadPrev: boolean;
  /** Whether the row was new to this device. */
  created: boolean;
  at: number;
  /** Undone from here, or changed again since by the person: nothing left to undo. Missing while it stands. */
  settled?: 'undone' | 'changed';
}

export interface Snapshot {
  rows: RowRecord[];
  outbox: OutboxItem[];
  agentEdits: AgentEdit[];
  meta: Map<string, unknown>;
}

export interface Store {
  load(): Promise<Snapshot>;
  putRows(rows: RowRecord[], deleted: string[]): Promise<void>;
  putOutbox(items: OutboxItem[]): Promise<void>;
  dropOutbox(ns: number[]): Promise<void>;
  putAgentEdits(edits: AgentEdit[]): Promise<void>;
  setMeta(key: string, value: unknown): Promise<void>;
  /**
   * Saves the cursor, unless a tab has rebuilt the copy since `epoch` (the
   * `epoch` meta value this tab loaded, or its own last `clearRows`): this
   * tab's cursor then says nothing about the rows saved now. Returns
   * whether it was saved.
   */
  putCursor(cursor: number, epoch: number): Promise<boolean>;
  /**
   * Forgets every row and the cursor, keeping the outbox, pictures and
   * settings, and starts a new epoch, which it returns.
   */
  clearRows(): Promise<number>;
  /** Removes everything this device holds. */
  wipe(): Promise<void>;
}

/**
 * Version 2: issues are called tasks. Changes still waiting to be pushed
 * get the new names, so none is lost. Rows, agent marks and the cursor are
 * dropped, and the next sync pulls everything again under the new names.
 */
async function renameIssuesToTasks(tx: IDBPTransaction<unknown, ArrayLike<string>, 'versionchange'>): Promise<void> {
  const outbox = tx.objectStore('outbox');
  for (const item of (await outbox.getAll()) as OutboxItem[]) {
    const entity = (item.entity as string) === 'issue' ? 'task' : item.entity;
    const field = item.field === 'issue_id' ? 'task_id' : item.field;
    if (entity !== item.entity || field !== item.field) await outbox.put({ ...item, entity, field });
  }
  await tx.objectStore('rows').clear();
  await tx.objectStore('agentEdits').clear();
  await tx.objectStore('meta').delete('cursor');
}

/**
 * Version 3: the app knows interests. Older copies skipped interest rows
 * while moving the cursor past them, so the cursor goes and the next sync
 * pulls everything again; rows already here are kept and the per-field
 * clocks skip what they hold.
 */
async function learnInterests(tx: IDBPTransaction<unknown, ArrayLike<string>, 'versionchange'>): Promise<void> {
  await tx.objectStore('meta').delete('cursor');
}

/**
 * Version 4: the app knows notes. As for interests, older copies skipped
 * note rows while moving the cursor past them, so the cursor goes and the
 * next sync pulls everything again.
 */
async function learnNotes(tx: IDBPTransaction<unknown, ArrayLike<string>, 'versionchange'>): Promise<void> {
  await tx.objectStore('meta').delete('cursor');
}

/**
 * Version 5: the app knows settings. As for interests, older copies
 * skipped settings rows while moving the cursor past them, so the cursor
 * goes and the next sync pulls everything again.
 */
async function learnSettings(tx: IDBPTransaction<unknown, ArrayLike<string>, 'versionchange'>): Promise<void> {
  await tx.objectStore('meta').delete('cursor');
}

/**
 * Version 6: the app knows links, canvases, placements and frames. As for
 * interests, older copies skipped those rows while moving the cursor past
 * them, so the cursor goes and the next sync pulls everything again.
 *
 * The last such bump: the saved cursor now stays below the first row of a
 * kind the app doesn't know (see `Replica.setCursor`), so an updated app
 * pulls those rows on its own.
 */
async function learnCanvases(tx: IDBPTransaction<unknown, ArrayLike<string>, 'versionchange'>): Promise<void> {
  await tx.objectStore('meta').delete('cursor');
}

/**
 * Version 7: areas are called spaces, projects topics, and a note is a task
 * with no status. Changes still waiting to be pushed get the new names (see
 * upgrade.ts), read beside the rows as they were. Then rows, agent marks
 * and the cursor go, and the next sync pulls everything again. Pictures
 * waiting to be sent, or kept to show offline, get a place of their own.
 */
async function moveToSpaces(
  db: IDBPDatabase<unknown>,
  tx: IDBPTransaction<unknown, ArrayLike<string>, 'versionchange'>,
): Promise<void> {
  db.createObjectStore('files', { keyPath: 'id' });
  const outbox = tx.objectStore('outbox');
  const [waiting, rows] = await Promise.all([outbox.getAll(), tx.objectStore('rows').getAll()]);
  await outbox.clear();
  for (const item of upgradeOutbox(waiting as OutboxItem[], rows as OldRow[], Date.now())) await outbox.put(item);
  await tx.objectStore('rows').clear();
  await tx.objectStore('agentEdits').clear();
  await tx.objectStore('meta').delete('cursor');
}

export const DB_NAME = 'slate';

/** What the device copy tells the app about other tabs. */
export interface StoreEvents {
  /**
   * This tab needs a newer copy, and a tab still on the old one holds it
   * open. Opening goes on once that tab closes or reloads.
   */
  blocked?(): void;
  /**
   * Another tab needs a newer copy. This one is let go so the other can
   * open, after `beforeClose` saves what's pending; nothing more is saved here.
   */
  replaced?(): void;
  beforeClose?(): Promise<void>;
}

export class IdbStore implements Store, FileStore {
  private db: Promise<IDBPDatabase>;
  /** Set by the app before anything opens. */
  events: StoreEvents = {};
  /** Set once this tab closes the copy on purpose; it isn't opened again. */
  private closed = false;

  constructor(private name = DB_NAME) {
    this.db = this.open();
  }

  private open(): Promise<IDBPDatabase> {
    // Arrow functions, so `this.events` is read when the event comes, after
    // the app has set it.
    return openDB(this.name, 7, {
      blocked: () => this.events.blocked?.(),
      blocking: () => void this.letGo(),
      async upgrade(db, oldVersion, _newVersion, tx) {
        if (oldVersion < 1) {
          db.createObjectStore('rows', { keyPath: 'key' });
          db.createObjectStore('outbox', { keyPath: 'n' });
          db.createObjectStore('agentEdits', { keyPath: 'key' });
          db.createObjectStore('meta');
          db.createObjectStore('files', { keyPath: 'id' });
          return;
        }
        if (oldVersion < 2) await renameIssuesToTasks(tx);
        if (oldVersion < 3) await learnInterests(tx);
        if (oldVersion < 4) await learnNotes(tx);
        if (oldVersion < 5) await learnSettings(tx);
        if (oldVersion < 6) await learnCanvases(tx);
        if (oldVersion < 7) await moveToSpaces(db, tx);
      },
    });
  }

  /**
   * Runs `op` on the copy. If the browser closed the connection under this
   * tab (Safari does after a while in the background, and a storage hiccup
   * can), opens it again and tries once more.
   */
  private async run<T>(op: (db: IDBPDatabase) => Promise<T>): Promise<T> {
    const opened = this.db;
    try {
      return await op(await opened);
    } catch (e) {
      if (this.closed || !lostConnection(e)) throw e;
      console.warn('slate: the device copy closed under this tab; opening it again', e);
      // Two writes failing together open it once.
      if (this.db === opened) {
        await opened.then((db) => db.close()).catch(() => {});
        this.db = this.open();
      }
      return op(await this.db);
    }
  }

  /** Saves what's pending and closes, so a newer tab can open the copy. */
  private async letGo(): Promise<void> {
    const db = await this.db;
    await this.events.beforeClose?.().catch(() => {});
    this.closed = true;
    db.close();
    this.events.replaced?.();
  }

  load(): Promise<Snapshot> {
    return this.run(async (db) => {
      const tx = db.transaction(['rows', 'outbox', 'agentEdits', 'meta']);
      const [rows, outbox, agentEdits, keys, values] = await Promise.all([
        tx.objectStore('rows').getAll(),
        tx.objectStore('outbox').getAll(),
        tx.objectStore('agentEdits').getAll(),
        tx.objectStore('meta').getAllKeys(),
        tx.objectStore('meta').getAll(),
      ]);
      const meta = new Map<string, unknown>(keys.map((k, i) => [String(k), values[i]]));
      return { rows, outbox, agentEdits, meta };
    });
  }

  putRows(rows: RowRecord[], deleted: string[]): Promise<void> {
    return this.run(async (db) => {
      const tx = db.transaction('rows', 'readwrite');
      // Another tab may have saved newer fields of the same row: merge, field
      // by field, rather than put this tab's whole row over them.
      for (const r of rows) {
        const saved = (await tx.store.get(r.key)) as RowRecord | undefined;
        await tx.store.put(mergeRecord(saved, plain(r)));
      }
      for (const k of deleted) await tx.store.delete(k);
      await tx.done;
    });
  }

  putOutbox(items: OutboxItem[]): Promise<void> {
    return this.run(async (db) => {
      const tx = db.transaction('outbox', 'readwrite');
      for (const i of items) tx.store.put(plain(i));
      // Now, not once each is answered: the page may be closing, and wouldn't be there to hear it.
      tx.commit();
      await tx.done;
    });
  }

  dropOutbox(ns: number[]): Promise<void> {
    return this.run(async (db) => {
      const tx = db.transaction('outbox', 'readwrite');
      for (const n of ns) tx.store.delete(n);
      await tx.done;
    });
  }

  putAgentEdits(edits: AgentEdit[]): Promise<void> {
    return this.run(async (db) => {
      const tx = db.transaction('agentEdits', 'readwrite');
      for (const e of edits) tx.store.put(plain(e));
      await tx.done;
    });
  }

  allFiles(): Promise<KeptFile[]> {
    return this.run((db) => db.getAll('files'));
  }

  putFile(file: KeptFile): Promise<void> {
    return this.run(async (db) => {
      const tx = db.transaction('files', 'readwrite');
      // Out of room ends the whole transaction, so that's the error to give.
      tx.store.put({ ...file }).catch(() => {});
      await tx.done;
    });
  }

  dropFile(id: string): Promise<void> {
    return this.run((db) => db.delete('files', id));
  }

  setMeta(key: string, value: unknown): Promise<void> {
    return this.run(async (db) => {
      await db.put('meta', plain(value), key);
    });
  }

  putCursor(cursor: number, epoch: number): Promise<boolean> {
    return this.run(async (db) => {
      const tx = db.transaction('meta', 'readwrite');
      const now = Number((await tx.store.get('epoch')) ?? 0);
      if (now !== epoch) {
        await tx.done;
        return false;
      }
      await tx.store.put(cursor, 'cursor');
      await tx.done;
      return true;
    });
  }

  clearRows(): Promise<number> {
    return this.run(async (db) => {
      const tx = db.transaction(['rows', 'agentEdits', 'meta'], 'readwrite');
      const meta = tx.objectStore('meta');
      const epoch = Number((await meta.get('epoch')) ?? 0) + 1;
      await Promise.all([
        tx.objectStore('rows').clear(),
        tx.objectStore('agentEdits').clear(),
        meta.delete('cursor'),
        meta.put(epoch, 'epoch'),
        tx.done,
      ]);
      return epoch;
    });
  }

  async wipe(): Promise<void> {
    this.closed = true;
    const db = await this.db;
    db.close();
    await deleteDB(this.name);
  }
}

/** Keeps nothing; the app pulls everything again on every open. */
export class MemoryStore implements Store {
  meta = new Map<string, unknown>();
  rows = new Map<string, RowRecord>();
  outbox = new Map<number, OutboxItem>();
  agentEdits = new Map<string, AgentEdit>();

  constructor(private keepsData = true) {}

  async load(): Promise<Snapshot> {
    return {
      rows: [...this.rows.values()],
      outbox: [...this.outbox.values()],
      agentEdits: [...this.agentEdits.values()],
      meta: new Map(this.meta),
    };
  }
  async putRows(rows: RowRecord[], deleted: string[]) {
    if (!this.keepsData) return;
    for (const r of rows) this.rows.set(r.key, mergeRecord(this.rows.get(r.key), structuredClone(r)));
    for (const k of deleted) this.rows.delete(k);
  }
  async putOutbox(items: OutboxItem[]) {
    if (!this.keepsData) return;
    for (const i of items) this.outbox.set(i.n, structuredClone(i));
  }
  async dropOutbox(ns: number[]) {
    for (const n of ns) this.outbox.delete(n);
  }
  async putAgentEdits(edits: AgentEdit[]) {
    if (!this.keepsData) return;
    for (const e of edits) this.agentEdits.set(e.key, structuredClone(e));
  }
  async setMeta(key: string, value: unknown) {
    this.meta.set(key, value);
  }
  async putCursor(cursor: number, epoch: number) {
    if (Number(this.meta.get('epoch') ?? 0) !== epoch) return false;
    this.meta.set('cursor', cursor);
    return true;
  }
  async clearRows() {
    this.rows.clear();
    this.agentEdits.clear();
    this.meta.delete('cursor');
    const epoch = Number(this.meta.get('epoch') ?? 0) + 1;
    this.meta.set('epoch', epoch);
    return epoch;
  }
  async wipe() {
    this.rows.clear();
    this.outbox.clear();
    this.agentEdits.clear();
    this.meta.clear();
  }
}

/**
 * A saved row with another copy of it laid on top, field by field: the
 * newer clock wins, as on the server. Two tabs share one device copy, and
 * each saves the rows it changed; without this, a tab that hadn't pulled
 * yet would put back old values another tab had already saved, and the
 * saved cursor would keep them from ever coming back.
 */
export function mergeRecord(saved: RowRecord | undefined, rec: RowRecord): RowRecord {
  const { undo, ...whole } = rec;
  if (!saved) return undo ? whole : rec;
  const row = { ...saved.row } as Record<string, unknown> & Row;
  const hlc = { ...saved.hlc };
  const incoming = rec.row as Record<string, unknown> & Row;
  for (const [field, h] of Object.entries(rec.hlc)) {
    const mine = hlc[field];
    if (mine !== undefined && mine >= h) continue;
    hlc[field] = h;
    row[field] = incoming[field];
    // A task's completed time follows its status.
    if (field === 'status' && 'completed' in incoming) row.completed = incoming.completed;
    if (field === 'status' && 'closed' in incoming) row.closed = incoming.closed;
  }
  // A refused change goes back to what came before it, older clock and
  // all, or to no clock if the field had none.
  for (const [field, refused] of Object.entries(undo ?? {})) {
    if (!refused.includes(saved.hlc[field]!)) continue;
    const h = rec.hlc[field];
    if (h === undefined) delete hlc[field];
    else hlc[field] = h;
    row[field] = incoming[field];
    if (field === 'status' && 'completed' in incoming) row.completed = incoming.completed;
    if (field === 'status' && 'closed' in incoming) row.closed = incoming.closed;
  }
  // Times with no clock of their own cover both copies.
  if (incoming.created) row.created = row.created ? Math.min(row.created, incoming.created) : incoming.created;
  row.updated = Math.max(row.updated ?? 0, incoming.updated ?? 0);
  return { ...whole, row, hlc };
}

/** The errors IndexedDB gives once a connection has been closed or broken. */
function lostConnection(e: unknown): boolean {
  return e instanceof DOMException && (e.name === 'InvalidStateError' || e.name === 'UnknownError');
}

/** IndexedDB can't store Svelte's state proxies; a plain copy can. */
function plain<T>(v: T): T {
  return v === undefined ? v : JSON.parse(JSON.stringify(v));
}
