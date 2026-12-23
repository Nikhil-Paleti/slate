// Changes still waiting to be sent when the device's copy moves to version 7,
// where areas became spaces, projects became topics, and a note became a task
// with no status. `upgradeOutbox` gives each its new name, so nothing done
// offline is lost. It reads the names of the copy it upgrades, not today's
// types, and doesn't change once a release has it.

import { msOf } from './hlc';

/** A waiting change as version 6 kept it. */
export interface OldItem {
  n: number;
  entity: string;
  id: string;
  field: string;
  value: unknown;
  hlc: string;
  prev?: { value: unknown; hlc: string | null };
}

/** A saved row as version 6 kept it, with each field's clock. */
export interface OldRow {
  key: string;
  row: object;
  hlc: Record<string, string>;
}

const ENTITIES: Record<string, string> = { interest: 'space', project: 'topic', areaitem: 'spaceitem' };
const FIELDS: Record<string, string> = { interest_id: 'space_id', project_id: 'topic_id', area_view: 'space_view' };

/** What slate no longer keeps. The old spaces go first: `space_id` meant one of those. */
function gone({ entity, field }: OldItem): boolean {
  return (
    entity === 'space' ||
    (field === 'space_id' && ['label', 'project', 'task', 'habit'].includes(entity)) ||
    (entity === 'interest' && field === 'budget') ||
    (entity === 'habit' && field === 'minutes')
  );
}

const closing = (status: unknown) => status === 'done' || status === 'canceled';
/** The newest change to a field: clocks sort as text. */
const newest = (items: OldItem[]) => items.reduce<OldItem | undefined>((a, b) => (a && a.hlc > b.hlc ? a : b), undefined);
/** What a field's first waiting change was made on: its `prev` is what the server had. */
const first = (items: OldItem[], field: string) => items.find((i) => i.field === field);
const later = (a: string, b: string | undefined) => (b !== undefined && b > a ? b : a);

/** The waiting changes under their new names, in order. `rows` is the copy as it was, and `now` stops a timer. */
export function upgradeOutbox(outbox: readonly OldItem[], rows: readonly OldRow[], now: number): OldItem[] {
  const saved = new Map(rows.map((r) => [r.key, r]));
  const byRow = new Map<string, OldItem[]>();
  for (const item of [...outbox].sort((a, b) => a.n - b.n)) {
    if (gone(item)) continue;
    const key = `${item.entity}/${item.id}`;
    byRow.set(key, [...(byRow.get(key) ?? []), item]);
  }
  const kept: OldItem[] = [];
  for (const [key, items] of byRow) {
    const row = saved.get(key);
    if (items[0]!.entity === 'task') kept.push(...withStatus(items, row));
    else if (items[0]!.entity === 'timeentry') kept.push(...stopped(items, row, now));
    else kept.push(...items);
  }
  // In the order they were made; one added beside another comes just before it.
  const start = Math.min(...kept.map((i) => i.n));
  return kept
    .sort((a, b) => a.n - b.n)
    .map((i, k) => ({ ...i, entity: ENTITIES[i.entity] ?? i.entity, field: FIELDS[i.field] ?? i.field, n: start + k }));
}

/** A task's changes, with `kind` and `status` as the one `status`: null for a note. */
function withStatus(items: OldItem[], row: OldRow | undefined): OldItem[] {
  const was = (row?.row ?? {}) as { kind?: string; status?: string; archived_at?: number | null };
  const kind = newest(items.filter((i) => i.field === 'kind'));
  const status = newest(items.filter((i) => i.field === 'status'));
  const rest = items.filter((i) => i.field !== 'kind' && i.field !== 'status');
  const change = (from: OldItem, field: string, value: unknown, hlc = from.hlc): OldItem => {
    // No `prev`: refused, the field comes from the server again.
    const { prev: _, ...item } = from;
    return { ...item, field, value, hlc };
  };

  // A note has no done any more: one ticked off is archived, and the server archived those it had.
  // One he archived or brought back himself stays as he left it.
  const archive = (from: OldItem, at: number | null, hlc = from.hlc): OldItem[] =>
    was.archived_at != null || items.some((i) => i.field === 'archived_at') ? [] : [change(from, 'archived_at', at, hlc)];

  if ((kind?.value ?? was.kind) === 'note') {
    const out = kind ? [change(kind, 'status', null), ...rest] : rest;
    // Ticked off here, or made a note when it was done.
    const ticked = status ?? kind;
    if (ticked && closing(status?.value ?? was.status)) return [...archive(ticked, msOf(ticked.hlc)), ...out];
    // Ticked open again.
    if (status && !kind && closing(status.prev?.value)) return [...archive(status, null), ...out];
    return out;
  }
  // A note made a task takes the status it showed, from whichever change came last.
  if (kind) {
    const at = later(kind.hlc, status?.hlc);
    const out = [change(kind, 'status', status?.value ?? was.status ?? 'todo', at), ...rest];
    // As a note it was ticked off, which the server took as archived.
    return kind.prev?.hlc && closing(first(items, 'status')?.prev?.value ?? was.status) ? [...archive(kind, null, at), ...out] : out;
  }
  if (status) return items;
  // Made here with no word on its status, which meant a task to do and would now mean a note.
  const title = items.find((i) => i.field === 'title');
  const made = title?.prev?.hlc === null && !row?.hlc.status && !row?.hlc.kind;
  return made ? [change(title!, 'status', was.status ?? 'todo'), ...items] : items;
}

/** A time entry's changes. There are no timers, so one started here that still runs ends now. */
function stopped(items: OldItem[], row: OldRow | undefined, now: number): OldItem[] {
  const out = items.filter((i) => i.field !== 'ended_at' || i.value !== null);
  const start = newest(out.filter((i) => i.field === 'started_at'));
  // One the server knows was ended there.
  if (!start || row?.hlc.ended_at || start.prev?.hlc || out.some((i) => i.field === 'ended_at')) return out;
  const { prev: _, ...item } = start;
  return [{ ...item, field: 'ended_at', value: Math.max(now, Number(start.value)) }, ...out];
}
