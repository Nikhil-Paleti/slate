// The app's in-memory copy of slate. Screens read the maps here and call
// `edit`/`create`; every edit is applied locally first, stamped with this
// device's clock and queued in the outbox for sync.ts to push. Changes from
// the server go through `applyRemote`. Both use the server's rule: per
// field, the newest clock wins.

import { SvelteMap } from 'svelte/reactivity';
import { Clock, msOf } from './hlc';
import type { AgentEdit, OutboxItem, RowRecord, Snapshot, Store } from './persist';
import { newShortId } from './short-id';
import {
  ENTITIES,
  blank,
  type SpaceItem,
  type FileInfo,
  type Change,
  type CheckItem,
  type Checkin,
  type Canvas,
  type Entity,
  type Frame,
  type Habit,
  type Kept,
  type Space,
  type Task,
  type Label,
  type Link,
  type LoggedChange,
  type Placement,
  type Topic,
  type Row,
  type Rows,
  type Setting,
  type TimeEntry,
} from './types';

/** Agent edits to these are kept and can be undone. */
const TRACKED: ReadonlySet<Entity> = new Set(['task', 'topic']);

/** Fields slate fills in, never shown as an agent's edit. */
const SERVER_FIELDS = new Set(['short_id', 'old_id', 'agent', 'repeat_day', 'missed_on']);
/** The server refuses stamps further ahead of its clock than this. */
const MAX_LEAD_MS = 5 * 60 * 1000;

export function rowKey(entity: Entity, id: string): string {
  return `${entity}/${id}`;
}

export class Replica {
  readonly labels = new SvelteMap<string, Label>();
  readonly spaces = new SvelteMap<string, Space>();
  readonly topics = new SvelteMap<string, Topic>();
  readonly tasks = new SvelteMap<string, Task>();
  readonly habits = new SvelteMap<string, Habit>();
  readonly checkins = new SvelteMap<string, Checkin>();
  readonly checkitems = new SvelteMap<string, CheckItem>();
  readonly timeentries = new SvelteMap<string, TimeEntry>();
  readonly settings = new SvelteMap<string, Setting>();
  readonly links = new SvelteMap<string, Link>();
  readonly canvases = new SvelteMap<string, Canvas>();
  readonly placements = new SvelteMap<string, Placement>();
  readonly frames = new SvelteMap<string, Frame>();
  readonly spaceitems = new SvelteMap<string, SpaceItem>();
  readonly files = new SvelteMap<string, FileInfo>();
  /** Spaces past the first, by the id of the topic, task or note they were added to: from `spaceitems`. */
  readonly moreSpaces = new SvelteMap<string, readonly string[]>();
  readonly agentEdits = new SvelteMap<string, AgentEdit>();
  /** Local changes the server hasn't taken yet. */
  outbox = $state<OutboxItem[]>([]);
  /** Last server seq this device has. */
  cursor = $state(0);

  clock: Clock;
  private hlc = new Map<string, Record<string, string>>();
  /**
   * Outbox numbers start from when the tab opened, times 1000, plus a
   * little randomness, so two tabs writing the shared outbox don't reuse
   * each other's numbers.
   */
  private nextN = Date.now() * 1000 + Math.floor(Math.random() * 1000);
  private dirtyRows = new Set<string>();
  /** Rows to take off the device: made here, and every field refused. */
  private deadRows = new Set<string>();
  /** Per row, fields put back after a refusal, with the refused clocks. */
  private undone = new Map<string, Record<string, string[]>>();
  private dirtyEdits = new Set<string>();
  private flushTimer: ReturnType<typeof setTimeout> | null = null;
  private flushing: Promise<void> = Promise.resolve();
  /**
   * Outbox writes, in order, on their own chain: an edit is saved at once,
   * not after a batch of rows still being written. A row write that fails
   * or stalls doesn't hold the edit back; pushing one twice is harmless.
   */
  private outboxWrites: Promise<void> = Promise.resolve();
  /** Set once a write to the device failed; the saved cursor then stays put. */
  private writeFailed = false;
  /**
   * The seq of the first change this app couldn't read (a kind of row from
   * a newer server). The saved cursor stays below it, so once the app is
   * updated and knows that kind, the next open pulls those rows again.
   */
  private unknownFrom: number | null = null;
  /**
   * Which rebuild of the device copy this tab's rows and cursor belong to.
   * Another tab that rebuilds starts a new one, and this tab's cursor is no
   * longer saved over it.
   */
  private epoch = 0;
  /** Called the first time a write to the device fails (disk full, say). */
  onWriteError: ((e: unknown) => void) | null = null;

  constructor(
    readonly store: Store,
    readonly clientId: string,
  ) {
    this.clock = new Clock(clientId);
  }

  table<E extends Entity>(entity: E): SvelteMap<string, Rows[E]> {
    const tables = {
      label: this.labels,
      space: this.spaces,
      topic: this.topics,
      task: this.tasks,
      habit: this.habits,
      checkin: this.checkins,
      checkitem: this.checkitems,
      timeentry: this.timeentries,
      setting: this.settings,
      link: this.links,
      canvas: this.canvases,
      placement: this.placements,
      frame: this.frames,
      spaceitem: this.spaceitems,
      file: this.files,
    };
    return tables[entity] as unknown as SvelteMap<string, Rows[E]>;
  }

  /** Fills the maps from what the device saved. */
  load(snap: Snapshot): void {
    for (const rec of snap.rows) {
      if (!known(rec.entity)) continue;
      // A row saved before the app knew a field lacks it: it starts as a blank row's.
      this.put(rec.entity, rec.row.id, { ...blank(rec.entity, rec.row.id), ...rec.row });
      this.hlc.set(rec.key, rec.hlc);
      for (const h of Object.values(rec.hlc)) this.clock.observe(h, 0);
    }
    for (const e of snap.agentEdits) this.agentEdits.set(e.key, e);
    this.outbox = [...snap.outbox].sort((a, b) => a.n - b.n);
    this.nextN = Math.max(this.nextN, (this.outbox.at(-1)?.n ?? 0) + 1);
    for (const c of this.outbox) this.clock.observe(c.hlc, 0);
    this.cursor = Number(snap.meta.get('cursor') ?? 0);
    this.epoch = Number(snap.meta.get('epoch') ?? 0);
    // Rows are written 50ms after an edit, the outbox at once: a tab closed
    // in between left a row without the edit. Laying the outbox back on top
    // shows it again; anything already in the row is skipped by its clock.
    this.replayOutbox();
  }

  /** A row that shows but isn't made yet, and what makes it. */
  private held: { id: string; make: () => void } | null = null;

  /**
   * Holds a new row back until there's something in it: `make` runs just
   * before the first edit to it, or to a row that points at it.
   */
  hold(id: string, make: () => void): void {
    this.held = { id, make };
  }

  /** Makes the row `id` now, if it's held back. */
  makeHeld(id: string): void {
    if (this.held?.id !== id) return;
    const { make } = this.held;
    this.held = null;
    make();
  }

  /** Forgets the row `id` if it's still held back: nothing went in it. */
  dropHeld(id: string): void {
    if (this.held?.id === id) this.held = null;
  }

  /**
   * Sets fields on a row, locally first, and queues them for the server.
   * Fields go in the order given, so put references (task_id) before
   * anything that depends on them.
   */
  edit<E extends Entity>(entity: E, id: string, fields: Partial<Rows[E]>): void {
    if (this.held && [id, ...Object.values(fields)].includes(this.held.id)) this.makeHeld(this.held.id);
    const items: OutboxItem[] = [];
    for (const [field, value] of Object.entries(fields)) {
      if (field === 'id' || value === undefined) continue;
      const change: Change = { entity, id, field, value, hlc: this.clock.tick() };
      const prev = this.fieldNow(entity, id, field);
      this.apply(change);
      items.push({ ...change, n: this.nextN++, prev });
      // Editing a field an agent changed settles it: history keeps it, with nothing left to undo.
      this.settleAgentEdit(`${entity}/${id}/${field}`, 'changed');
    }
    if (!items.length) return;
    this.outbox = [...this.outbox, ...items];
    this.writeOutbox(() => this.store.putOutbox(items));
    this.scheduleFlush();
    this.onLocalEdit?.();
  }

  /** Makes a new row and returns its id. A task gets its short id with it. */
  create<E extends Entity>(entity: E, fields: Partial<Rows[E]>): string {
    const id = uuidv7();
    this.edit(entity, id, entity === 'task' ? { short_id: newShortId(), ...fields } : fields);
    return id;
  }

  /**
   * Runs edits that belong together, and returns a function that puts every
   * field back, last first; a row they made is deleted.
   */
  withUndo(run: () => void): () => void {
    const had = new Set(this.hlc.keys());
    const start = this.outbox.length;
    run();
    const done = this.outbox.slice(start);
    return () => {
      const gone = new Set<string>();
      for (const { entity, id, field, prev } of done.reverse()) {
        const key = rowKey(entity, id);
        if (had.has(key)) this.edit(entity, id, { [field]: prev?.value ?? null } as Partial<Rows[Entity]>);
        else if (!gone.has(key)) {
          gone.add(key);
          this.edit(entity, id, { deleted: true } as Partial<Rows[Entity]>);
        }
      }
    };
  }

  /**
   * Runs edits that belong together, and returns each field they changed,
   * with its value before and after. A row they made was deleted before.
   */
  changesOf(run: () => void): Kept[] {
    const had = new Set(this.hlc.keys());
    const start = this.outbox.length;
    run();
    return this.outbox.slice(start).map(({ entity, id, field, value, prev }) => {
      const made = !had.has(rowKey(entity, id));
      const was = made ? (field === 'deleted' ? true : null) : (prev?.value ?? null);
      return [entity, id, field, was, value] as Kept;
    });
  }

  /** Called after a local edit; sync.ts pushes. */
  onLocalEdit: (() => void) | null = null;

  /**
   * Applies a change pulled from the server. Returns whether it changed
   * anything. With `trackAgents`, an agent's change is kept as an
   * AgentEdit so the task's history can name it and undo it.
   */
  applyRemote(c: LoggedChange, trackAgents: boolean): boolean {
    // A kind of row from a newer server than this app knows: skip it
    // rather than fail the whole pull, and keep the saved cursor below it.
    if (!known(c.entity)) {
      if (this.unknownFrom === null || c.seq < this.unknownFrom) this.unknownFrom = c.seq;
      return false;
    }
    this.clock.observe(c.hlc);
    const before = this.table(c.entity).get(c.id) as Row | undefined;
    const prev = before ? (before as unknown as Record<string, unknown>)[c.field] : undefined;
    if (!this.apply(c)) {
      this.underPending(c);
      return false;
    }
    const key = `${c.entity}/${c.id}/${c.field}`;
    // The person's own newer edit, from another device: undoing the agent's would lose it.
    if (!c.agent) this.settleAgentEdit(key, 'changed');
    if (
      trackAgents &&
      c.agent &&
      TRACKED.has(c.entity) &&
      !SERVER_FIELDS.has(c.field) &&
      (before === undefined || !sameValue(prev, c.value))
    ) {
      // Making the row has an entry of its own, so a later change to any field can't take its place.
      if (before === undefined) {
        this.keepAgentEdit({
          key: `${c.entity}/${c.id}/made`,
          entity: c.entity,
          id: c.id,
          field: 'made',
          agent: c.agent,
          value: true,
          prev: undefined,
          hadPrev: false,
          created: true,
          at: msOf(c.hlc),
        });
        return true;
      }
      const last = this.agentEdits.get(key);
      // One undone or edited over since is done with: undo goes back to the value after it.
      const older = last?.settled ? undefined : last;
      this.keepAgentEdit({
        key,
        entity: c.entity,
        id: c.id,
        field: c.field,
        agent: c.agent,
        value: c.value,
        // Undo goes back to what the device had before the first agent edit.
        prev: older ? older.prev : prev,
        hadPrev: older ? older.hadPrev : true,
        created: older?.created ?? false,
        at: msOf(c.hlc),
      });
    }
    return true;
  }

  /** Puts a row in its map, or takes it out with null. */
  private put(entity: Entity, id: string, row: Row | null): void {
    if (entity === 'spaceitem') this.indexSpace(this.spaceitems.get(id), -1);
    if (row) this.table(entity).set(id, row as never);
    else this.table(entity).delete(id);
    if (entity === 'spaceitem') this.indexSpace(row as SpaceItem | null, 1);
  }

  /** Adds a live space item to `moreSpaces`, or takes it out. */
  private indexSpace(item: SpaceItem | null | undefined, by: 1 | -1): void {
    const owner = item?.topic_id ?? item?.task_id;
    if (!item || item.deleted || !item.space_id || !owner) return;
    const rest = (this.moreSpaces.get(owner) ?? []).filter((a) => a !== item.space_id);
    if (by > 0) rest.push(item.space_id);
    if (rest.length) this.moreSpaces.set(owner, rest);
    else this.moreSpaces.delete(owner);
  }

  /** The core write: newest clock per field wins. */
  private apply(c: Change): boolean {
    const key = rowKey(c.entity, c.id);
    const clocks = this.hlc.get(key) ?? {};
    const current = clocks[c.field];
    if (current !== undefined && current >= c.hlc) return false;
    this.hlc.set(key, { ...clocks, [c.field]: c.hlc });
    this.deadRows.delete(key);

    const table = this.table(c.entity);
    const row = { ...(table.get(c.id) ?? blank(c.entity, c.id)) } as Record<string, unknown> & Row;
    const ms = msOf(c.hlc);
    row[c.field] = c.value;
    // What the upgrade wrote in a field that had no clock has none here either.
    if (ms) row.created = row.created ? Math.min(row.created, ms) : ms;
    row.updated = Math.max(row.updated, ms);
    if ((c.entity === 'task' || c.entity === 'topic') && c.field === 'status') {
      // Closed at the first done or canceled, as the server keeps it.
      const closing = c.value === 'done' || c.value === 'canceled';
      row.closed = closing ? ((row.closed as number | null) ?? ms) : null;
    }
    if (c.entity === 'task') {
      const task = row as unknown as Task;
      if (c.field === 'status') task.completed = c.value === 'done' ? ms : null;
    }
    this.put(c.entity, c.id, row);
    this.dirtyRows.add(key);
    this.scheduleFlush();
    return true;
  }

  /** A field's value and clock on this device now, for an outbox item's `prev`. */
  private fieldNow(entity: Entity, id: string, field: string): NonNullable<OutboxItem['prev']> {
    const hlc = this.hlc.get(rowKey(entity, id))?.[field] ?? null;
    const row = (this.table(entity).get(id) ?? blank(entity, id)) as unknown as Record<string, unknown>;
    return { value: row[field], hlc };
  }

  /**
   * A server change older than a pending local one to the same field: the
   * local one wins here, but if the server refuses it, this is what the
   * field goes back to, not what was here before.
   */
  private underPending(c: Change): void {
    const moved: OutboxItem[] = [];
    const outbox = this.outbox.map((i) => {
      if (i.entity !== c.entity || i.id !== c.id || i.field !== c.field || !i.prev) return i;
      if (c.hlc >= i.hlc || (i.prev.hlc !== null && c.hlc <= i.prev.hlc)) return i;
      const item = { ...i, prev: { value: c.value, hlc: c.hlc } };
      moved.push(item);
      return item;
    });
    if (!moved.length) return;
    this.outbox = outbox;
    this.writeOutbox(() => this.store.putOutbox(moved));
  }

  /**
   * Puts back the fields of changes the server refused, each to what it
   * was before, unless a newer change has set the field since. Returns
   * false if any can't be put back this way (no `prev`, from an older app),
   * and the whole copy needs pulling again.
   */
  restore(refused: OutboxItem[]): boolean {
    let all = true;
    // Newest first: two refused edits to one field end on the first's prev.
    for (const item of [...refused].sort((a, b) => b.n - a.n)) {
      const key = rowKey(item.entity, item.id);
      const clocks = { ...this.hlc.get(key) };
      if (clocks[item.field] !== item.hlc) continue;
      if (!item.prev) {
        all = false;
        continue;
      }
      const table = this.table(item.entity);
      const row = { ...(table.get(item.id) ?? blank(item.entity, item.id)) } as Record<string, unknown>;
      const { value, hlc } = item.prev;
      if (hlc === null) {
        delete clocks[item.field];
        row[item.field] = (blank(item.entity, item.id) as unknown as Record<string, unknown>)[item.field];
      } else {
        clocks[item.field] = hlc;
        row[item.field] = value;
      }
      if ((item.entity === 'task' || item.entity === 'topic') && item.field === 'status') {
        // As `apply` sets them, from the status put back.
        const at = hlc === null ? null : msOf(hlc);
        const closing = row.status === 'done' || row.status === 'canceled';
        row.closed = closing ? ((row.closed as number | null) ?? at) : null;
        if (item.entity === 'task') row.completed = row.status === 'done' ? at : null;
      }
      const undo = this.undone.get(key) ?? {};
      undo[item.field] = [...(undo[item.field] ?? []), item.hlc];
      this.undone.set(key, undo);
      if (!Object.keys(clocks).length) {
        // Made here and nothing of it taken: it doesn't exist.
        this.put(item.entity, item.id, null);
        this.hlc.delete(key);
        this.dirtyRows.delete(key);
        this.undone.delete(key);
        this.deadRows.add(key);
      } else {
        this.put(item.entity, item.id, row as unknown as Row);
        this.hlc.set(key, clocks);
        this.dirtyRows.add(key);
      }
    }
    this.scheduleFlush();
    return all;
  }

  /** Takes pushed changes out of the outbox. */
  settle(ns: number[]): void {
    if (!ns.length) return;
    const done = new Set(ns);
    this.outbox = this.outbox.filter((i) => !done.has(i.n));
    this.writeOutbox(() => this.store.dropOutbox(ns));
  }

  /**
   * Moves the cursor. Saved only after the rows it covers (call `flush`
   * first), never past a change this app couldn't read, and never once a
   * write has failed: a reload then pulls those changes again instead of
   * skipping them.
   */
  setCursor(cursor: number): void {
    this.cursor = cursor;
    const saved = this.unknownFrom === null ? cursor : Math.min(cursor, this.unknownFrom - 1);
    this.flushing = this.flushing
      .then(async () => {
        if (this.writeFailed) return;
        if (!(await this.store.putCursor(saved, this.epoch))) {
          console.warn("slate: another tab rebuilt the device copy, so this tab's cursor isn't saved");
        }
      })
      .catch((e) => this.writeError(e));
  }

  private writeOutbox(write: () => Promise<void>): void {
    this.outboxWrites = this.outboxWrites.then(write).catch((e) => this.writeError(e));
  }

  private writeError(e: unknown): void {
    console.error('slate: saving to this device failed', e);
    if (!this.writeFailed) this.onWriteError?.(e);
    this.writeFailed = true;
  }

  /**
   * Forgets every row so a full pull can rebuild them; the outbox stays
   * and is laid back on top by `replayOutbox`.
   */
  async clear(): Promise<void> {
    for (const e of ENTITIES) this.table(e).clear();
    this.moreSpaces.clear();
    this.agentEdits.clear();
    this.hlc.clear();
    this.dirtyRows.clear();
    this.deadRows.clear();
    this.undone.clear();
    this.dirtyEdits.clear();
    this.cursor = 0;
    this.unknownFrom = null;
    await this.flushing;
    this.epoch = await this.store.clearRows();
  }

  /**
   * Stamps changes again by the corrected clock, after the server refused
   * them for a clock too far ahead, and queues the new ones in their
   * place. The clock starts over first, from every stamp it still trusts,
   * since its own ticks ran ahead too. Rows keep the old stamps until a
   * rebuild lays the outbox back on top.
   */
  requeue(items: OutboxItem[]): OutboxItem[] {
    if (!items.length) return [];
    const old = new Set(items.map((i) => i.n));
    const limit = this.clock.now() + MAX_LEAD_MS;
    const clock = new Clock(this.clientId);
    clock.offset = this.clock.offset;
    const trust = (h: string) => {
      if (msOf(h) <= limit) clock.observe(h, 0);
    };
    for (const clocks of this.hlc.values()) Object.values(clocks).forEach(trust);
    for (const i of this.outbox) if (!old.has(i.n)) trust(i.hlc);
    this.clock = clock;
    const fresh = items.map(({ entity, id, field, value, prev }) => ({
      entity,
      id,
      field,
      value,
      hlc: clock.tick(),
      n: this.nextN++,
      ...(prev ? { prev } : {}),
    }));
    this.settle([...old]);
    this.outbox = [...this.outbox, ...fresh];
    this.writeOutbox(() => this.store.putOutbox(fresh));
    return fresh;
  }

  /** Applies pending local changes again, after a rebuild. */
  replayOutbox(): void {
    for (const c of this.outbox) this.apply(c);
  }

  /** The clock of the write a field holds on this device, if it was ever set. */
  clockOf(entity: Entity, id: string, field: string): string | undefined {
    return this.hlc.get(rowKey(entity, id))?.[field];
  }

  /** Puts a field back the way it was before an agent changed it. */
  undoAgentEdit(e: AgentEdit): void {
    if (e.settled) return;
    if (e.created) {
      this.edit(e.entity, e.id, { deleted: true });
      for (const k of [...this.agentEdits.keys()]) {
        if (k.startsWith(`${e.entity}/${e.id}/`)) this.settleAgentEdit(k, 'undone');
      }
      return;
    }
    if (e.hadPrev) this.edit(e.entity, e.id, { [e.field]: e.prev } as Partial<Rows[Entity]>);
    this.settleAgentEdit(`${e.entity}/${e.id}/${e.field}`, 'undone');
  }

  /** Notes that an agent's change no longer stands. It stays in the history; undone stays undone. */
  private settleAgentEdit(key: string, how: NonNullable<AgentEdit['settled']>): void {
    const e = this.agentEdits.get(key);
    if (!e || e.settled === 'undone' || e.settled === how) return;
    this.keepAgentEdit({ ...e, settled: how });
  }

  private keepAgentEdit(e: AgentEdit): void {
    this.agentEdits.set(e.key, e);
    this.dirtyEdits.add(e.key);
    this.scheduleFlush();
  }

  /** Writes changed rows and agent edits to the device, batched. */
  private scheduleFlush(): void {
    if (this.flushTimer) return;
    this.flushTimer = setTimeout(() => {
      this.flushTimer = null;
      void this.flush();
    }, 50);
  }

  async flush(): Promise<void> {
    if (this.flushTimer) {
      clearTimeout(this.flushTimer);
      this.flushTimer = null;
    }
    const rows: RowRecord[] = [];
    for (const key of this.dirtyRows) {
      const [entity, id] = splitKey(key);
      const row = this.table(entity).get(id);
      const undo = this.undone.get(key);
      if (row) rows.push({ key, entity, row, hlc: this.hlc.get(key) ?? {}, ...(undo ? { undo } : {}) });
    }
    const dead = [...this.deadRows];
    const edits = [...this.dirtyEdits].flatMap((k) => this.agentEdits.get(k) ?? []);
    this.dirtyRows.clear();
    this.deadRows.clear();
    this.undone.clear();
    this.dirtyEdits.clear();
    this.flushing = this.flushing
      .then(async () => {
        if (rows.length || dead.length) await this.store.putRows(rows, dead);
        if (edits.length) await this.store.putAgentEdits(edits);
      })
      .catch((e) => this.writeError(e));
    await Promise.all([this.flushing, this.outboxWrites]);
  }
}

function known(e: string): e is Entity {
  return (ENTITIES as readonly string[]).includes(e);
}

function splitKey(key: string): [Entity, string] {
  const i = key.indexOf('/');
  return [key.slice(0, i) as Entity, key.slice(i + 1)];
}

export function sameValue(a: unknown, b: unknown): boolean {
  return JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
}

/** A UUIDv7: time-ordered, made on the device so it can create offline. */
export function uuidv7(now = Date.now()): string {
  const b = crypto.getRandomValues(new Uint8Array(16));
  let ms = now;
  for (let i = 5; i >= 0; i--) {
    b[i] = ms % 256;
    ms = Math.floor(ms / 256);
  }
  b[6] = (b[6]! & 0x0f) | 0x70;
  b[8] = (b[8]! & 0x3f) | 0x80;
  const h = [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}
