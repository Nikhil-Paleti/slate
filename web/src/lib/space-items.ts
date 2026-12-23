// Which spaces a topic, task or note is in, and which one is its main space:
// the same rules as the server (src/spaces.rs). In the data a space is an
// space and a topic is a topic.
//
// - A topic is in the space in its own space_id and in each one a space
//   item adds.
// - A task or note in a live topic is in all of the topic's spaces; its own
//   space_id then counts for nothing. One with no topic is in its own.
//   Either way its own space items add more.
// - The main space gives the color, and time counts there alone, so nothing
//   is counted twice. It's the first one that isn't archived.
// - An archived space takes along only what's in no other space.

import { canvasId, placementId } from './canvas';
import { stableId } from './links';
import type { Replica } from './replica.svelte';
import type { Space, Topic, Task } from './types';

/** The rows the rules read, as the replica keeps them. */
export interface SpaceRows {
  readonly topics: ReadonlyMap<string, Topic>;
  readonly spaces: ReadonlyMap<string, Space>;
  /** Spaces past the first, by the id of the topic, task or note they were added to. */
  readonly moreSpaces: ReadonlyMap<string, readonly string[]>;
}

/** A space item's id: the same one on every device. */
export const spaceItemId = (item: string, space: string) => stableId('area', `${item}|${space}`);

function liveTopic(t: Pick<Task, 'topic_id'>, r: SpaceRows): Topic | null {
  const p = t.topic_id ? r.topics.get(t.topic_id) : undefined;
  return p && !p.deleted ? p : null;
}

type Ranked = (readonly [id: string | null | undefined, rank: number])[];

const more = (id: string, rank: number, r: SpaceRows): Ranked => (r.moreSpaces.get(id) ?? []).map((a) => [a, rank]);

const topicRows = (p: Topic, r: SpaceRows): Ranked => [[p.space_id, 0], ...more(p.id, 1, r)];

/** The live spaces of `rows`, each once: archived ones last, then by rank and their own order. */
function sorted(rows: Ranked, r: SpaceRows): Space[] {
  const ranks = new Map<string, number>();
  for (const [id, rank] of rows) if (id) ranks.set(id, Math.min(rank, ranks.get(id) ?? rank));
  const spaces = [...ranks.keys()].map((id) => r.spaces.get(id)).filter((i): i is Space => !!i && !i.deleted);
  if (spaces.length < 2) return spaces;
  const cmp = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
  return spaces.sort(
    (a, b) =>
      Number(a.state === 'archived') - Number(b.state === 'archived') ||
      ranks.get(a.id)! - ranks.get(b.id)! ||
      cmp(a.position, b.position) ||
      cmp(a.id, b.id),
  );
}

/** Every space a topic is in, the main one first. */
export function topicSpaces(p: Topic, r: SpaceRows): Space[] {
  return sorted(topicRows(p, r), r);
}

/** Every space a task or note is in, the main one first. */
export function taskSpaces(t: Task, r: SpaceRows): Space[] {
  const topic = liveTopic(t, r);
  return sorted([...(topic ? topicRows(topic, r) : [[t.space_id, 0] as const]), ...more(t.id, 2, r)], r);
}

/** The spaces a task or note was put in by hand, past any its topic brings. */
export function addedSpaces(t: Task, r: SpaceRows): Space[] {
  const topic = liveTopic(t, r);
  const theirs = new Set(topic ? topicSpaces(topic, r).map((a) => a.id) : []);
  return taskSpaces(t, r).filter((a) => !theirs.has(a.id));
}

/**
 * Whether a task or note was put in this space itself, not only through its
 * topic. Such work has a card on the space's canvas.
 */
export function ownIn(t: Task, space: string, r: Pick<SpaceRows, 'moreSpaces'>): boolean {
  return (t.space_id === space && !t.topic_id) || !!r.moreSpaces.get(t.id)?.includes(space);
}

/** Whether a task or note sits in nothing yet: no topic and no space. */
export function inNothing(t: Task, r: Pick<SpaceRows, 'moreSpaces'>): boolean {
  return !t.topic_id && !t.space_id && !r.moreSpaces.get(t.id)?.length;
}

/**
 * Puts a topic, task or note in exactly these spaces, the main one first. A
 * task in a topic is in the topic's spaces whatever is said here, so only
 * the others become its own. Out of a space, a task's card comes off that
 * canvas; its links stay.
 */
export function setSpaces(r: Replica, entity: 'topic' | 'task', id: string, spaces: readonly string[]): void {
  const want = [...new Set(spaces)];
  const row = entity === 'topic' ? r.topics.get(id) : r.tasks.get(id);
  if (!row) return;
  const had = [...(r.moreSpaces.get(id) ?? [])];
  const dropped: string[] = [];
  const topic = entity === 'task' ? liveTopic(row as Task, r) : null;
  let extra: string[];
  let theirs = new Set<string>();
  if (topic) {
    theirs = new Set(topicSpaces(topic, r).map((a) => a.id));
    extra = want.filter((a) => !theirs.has(a));
  } else {
    const main = want[0] ?? null;
    if (row.space_id !== main) {
      if (row.space_id) dropped.push(row.space_id);
      r.edit(entity, id, { space_id: main });
    }
    extra = want.slice(1);
  }
  for (const a of had) {
    // One his hand added and the topic brings too stays, for when the topic leaves it.
    if (extra.includes(a) || theirs.has(a)) continue;
    r.edit('spaceitem', spaceItemId(id, a), { deleted: true });
    dropped.push(a);
  }
  for (const a of extra) {
    if (had.includes(a)) continue;
    const item = spaceItemId(id, a);
    // One removed before comes back with the ends it had: they're set once.
    if (r.spaceitems.get(item)?.space_id) r.edit('spaceitem', item, { deleted: false });
    else r.edit('spaceitem', item, { space_id: a, [`${entity}_id`]: id, deleted: false });
  }
  if (entity !== 'task') return;
  for (const a of dropped) {
    if (want.includes(a)) continue;
    const place = placementId(canvasId(a), id);
    if (r.placements.get(place)?.deleted === false) r.edit('placement', place, { deleted: true });
  }
}

/** Puts it in one more space. */
export function addSpace(r: Replica, entity: 'topic' | 'task', id: string, space: string): void {
  const now = spacesNow(r, entity, id);
  if (!now.includes(space)) setSpaces(r, entity, id, [...now, space]);
}

/** Takes it out of a space it was put in. */
export function removeSpace(r: Replica, entity: 'topic' | 'task', id: string, space: string): void {
  setSpaces(
    r,
    entity,
    id,
    spacesNow(r, entity, id).filter((a) => a !== space),
  );
}

function spacesNow(r: Replica, entity: 'topic' | 'task', id: string): string[] {
  const row = entity === 'topic' ? r.topics.get(id) : r.tasks.get(id);
  const live = (a: string | null | undefined): a is string => !!a && r.spaces.get(a)?.deleted === false;
  return [row?.space_id, ...(r.moreSpaces.get(id) ?? [])].filter(live);
}
