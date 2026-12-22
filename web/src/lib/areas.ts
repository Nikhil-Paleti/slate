// Which areas a topic, task or note is in, and which one is its main area:
// the same rules as the server (src/areas.rs). In the data an area is an
// interest and a topic is a project.
//
// - A topic is in the area in its own interest_id and in each one an area
//   item adds.
// - A task or note in a live topic is in all of the topic's areas; its own
//   interest_id then counts for nothing. One with no topic is in its own.
//   Either way its own area items add more.
// - The main area gives the color, and time counts there alone, so nothing
//   is counted twice. It's the first one that isn't archived.
// - An archived area takes along only what's in no other area.

import { canvasId, placementId } from './canvas';
import { stableId } from './links';
import type { Replica } from './replica.svelte';
import type { Interest, Project, Task } from './types';

/** The rows the rules read, as the replica keeps them. */
export interface AreaRows {
  readonly projects: ReadonlyMap<string, Project>;
  readonly interests: ReadonlyMap<string, Interest>;
  /** Areas past the first, by the id of the topic, task or note they were added to. */
  readonly moreAreas: ReadonlyMap<string, readonly string[]>;
}

/** An area item's id: the same one on every device. */
export const areaItemId = (item: string, area: string) => stableId('area', `${item}|${area}`);

function liveTopic(t: Pick<Task, 'project_id'>, r: AreaRows): Project | null {
  const p = t.project_id ? r.projects.get(t.project_id) : undefined;
  return p && !p.deleted ? p : null;
}

type Ranked = (readonly [id: string | null | undefined, rank: number])[];

const more = (id: string, rank: number, r: AreaRows): Ranked => (r.moreAreas.get(id) ?? []).map((a) => [a, rank]);

const topicRows = (p: Project, r: AreaRows): Ranked => [[p.interest_id, 0], ...more(p.id, 1, r)];

/** The live areas of `rows`, each once: archived ones last, then by rank and their own order. */
function sorted(rows: Ranked, r: AreaRows): Interest[] {
  const ranks = new Map<string, number>();
  for (const [id, rank] of rows) if (id) ranks.set(id, Math.min(rank, ranks.get(id) ?? rank));
  const areas = [...ranks.keys()].map((id) => r.interests.get(id)).filter((i): i is Interest => !!i && !i.deleted);
  if (areas.length < 2) return areas;
  const cmp = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
  return areas.sort(
    (a, b) =>
      Number(a.state === 'archived') - Number(b.state === 'archived') ||
      ranks.get(a.id)! - ranks.get(b.id)! ||
      cmp(a.position, b.position) ||
      cmp(a.id, b.id),
  );
}

/** Every area a topic is in, the main one first. */
export function topicAreas(p: Project, r: AreaRows): Interest[] {
  return sorted(topicRows(p, r), r);
}

/** Every area a task or note is in, the main one first. */
export function taskAreas(t: Task, r: AreaRows): Interest[] {
  const topic = liveTopic(t, r);
  return sorted([...(topic ? topicRows(topic, r) : [[t.interest_id, 0] as const]), ...more(t.id, 2, r)], r);
}

/** The areas a task or note was put in by hand, past any its topic brings. */
export function addedAreas(t: Task, r: AreaRows): Interest[] {
  const topic = liveTopic(t, r);
  const theirs = new Set(topic ? topicAreas(topic, r).map((a) => a.id) : []);
  return taskAreas(t, r).filter((a) => !theirs.has(a.id));
}

/**
 * Whether a task or note was put in this area itself, not only through its
 * topic. Such work has a card on the area's canvas.
 */
export function ownIn(t: Task, area: string, r: Pick<AreaRows, 'moreAreas'>): boolean {
  return (t.interest_id === area && !t.project_id) || !!r.moreAreas.get(t.id)?.includes(area);
}

/** Whether a task or note sits in nothing yet: no topic and no area. */
export function inNothing(t: Task, r: Pick<AreaRows, 'moreAreas'>): boolean {
  return !t.project_id && !t.interest_id && !r.moreAreas.get(t.id)?.length;
}

/**
 * Puts a topic, task or note in exactly these areas, the main one first. A
 * task in a topic is in the topic's areas whatever is said here, so only
 * the others become its own. Out of an area, a task's card comes off that
 * canvas; its links stay.
 */
export function setAreas(r: Replica, entity: 'project' | 'task', id: string, areas: readonly string[]): void {
  const want = [...new Set(areas)];
  const row = entity === 'project' ? r.projects.get(id) : r.tasks.get(id);
  if (!row) return;
  const had = [...(r.moreAreas.get(id) ?? [])];
  const dropped: string[] = [];
  const topic = entity === 'task' ? liveTopic(row as Task, r) : null;
  let extra: string[];
  let theirs = new Set<string>();
  if (topic) {
    theirs = new Set(topicAreas(topic, r).map((a) => a.id));
    extra = want.filter((a) => !theirs.has(a));
  } else {
    const main = want[0] ?? null;
    if (row.interest_id !== main) {
      if (row.interest_id) dropped.push(row.interest_id);
      r.edit(entity, id, { interest_id: main });
    }
    extra = want.slice(1);
  }
  for (const a of had) {
    // One his hand added and the topic brings too stays, for when the topic leaves it.
    if (extra.includes(a) || theirs.has(a)) continue;
    r.edit('areaitem', areaItemId(id, a), { deleted: true });
    dropped.push(a);
  }
  for (const a of extra) {
    if (had.includes(a)) continue;
    const item = areaItemId(id, a);
    // One removed before comes back with the ends it had: they're set once.
    if (r.areaitems.get(item)?.interest_id) r.edit('areaitem', item, { deleted: false });
    else r.edit('areaitem', item, { interest_id: a, [`${entity}_id`]: id, deleted: false });
  }
  if (entity !== 'task') return;
  for (const a of dropped) {
    if (want.includes(a)) continue;
    const place = placementId(canvasId(a), id);
    if (r.placements.get(place)?.deleted === false) r.edit('placement', place, { deleted: true });
  }
}

/** Puts it in one more area. */
export function addArea(r: Replica, entity: 'project' | 'task', id: string, area: string): void {
  const now = areasNow(r, entity, id);
  if (!now.includes(area)) setAreas(r, entity, id, [...now, area]);
}

/** Takes it out of an area it was put in. */
export function removeArea(r: Replica, entity: 'project' | 'task', id: string, area: string): void {
  setAreas(
    r,
    entity,
    id,
    areasNow(r, entity, id).filter((a) => a !== area),
  );
}

function areasNow(r: Replica, entity: 'project' | 'task', id: string): string[] {
  const row = entity === 'project' ? r.projects.get(id) : r.tasks.get(id);
  const live = (a: string | null | undefined): a is string => !!a && r.interests.get(a)?.deleted === false;
  return [row?.interest_id, ...(r.moreAreas.get(id) ?? [])].filter(live);
}
