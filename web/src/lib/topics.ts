// What the screens do to topics (projects) and their areas (interests), past
// a single field: a new topic in its areas, a topic turned into an area, a
// topic dragged between areas, and an area deleted with somewhere for its
// work to go. Each returns a way back.

import { createProject } from './actions';
import { ownIn, setAreas, taskAreas, topicAreas } from './areas';
import { canvasId, ensureCanvas, framesOn, placementId } from './canvas';
import { between, placeAt } from './order';
import type { Replica } from './replica.svelte';
import type { Interest, Project, Task } from './types';

/** A new topic at the end of its space's list, in these areas, the main one first. Null with no name or no area. */
export function createTopic(r: Replica, spaceId: string, name: string, areas: readonly string[]): string | null {
  if (!areas.length) return null;
  const all = [...r.projects.values()].sort((a, b) => (a.position < b.position ? -1 : 1));
  const id = createProject(r, spaceId, name, all);
  if (id) setAreas(r, 'project', id, areas);
  return id;
}

/** Whether a topic was made before every topic had an area, or lost its last one. */
export function unsorted(p: Project, r: Replica): boolean {
  return !topicAreas(p, r).length;
}

/** Puts topics that have no area into one. */
export function putInArea(r: Replica, ids: readonly string[], area: string): () => void {
  return r.withUndo(() => {
    for (const id of ids) setAreas(r, 'project', id, [area]);
  });
}

/**
 * Moves a topic from one of its areas to another, keeping the rest and which
 * one is main; `index` is its place among the topics shown there, `shown`.
 */
export function moveTopic(
  r: Replica,
  id: string,
  from: string | null,
  to: string,
  shown: readonly Project[] = [],
  index?: number,
): () => void {
  return r.withUndo(() => {
    const p = r.projects.get(id);
    if (!p) return;
    const now = topicAreas(p, r).map((a) => a.id);
    if (from !== to) {
      const next = now.includes(to) ? now.filter((a) => a !== from) : now.map((a) => (a === from ? to : a));
      setAreas(r, 'project', id, next.includes(to) ? next : [...next, to]);
    }
    if (index === undefined) return;
    for (const [pid, position] of placeAt(shown, id, index)) r.edit('project', pid, { position });
  });
}

/**
 * Turns a topic into an area of its own: its tasks, notes and canvas move
 * right into it, and the topic goes away. Returns the area and a way back.
 */
export function makeArea(r: Replica, p: Project): { id: string; undo: () => void } {
  let id = '';
  const undo = r.withUndo(() => {
    const main = topicAreas(p, r)[0];
    const last =
      [...r.interests.values()]
        .filter((i) => !i.deleted)
        .map((i) => i.position)
        .sort()
        .at(-1) ?? '';
    id = r.create('interest', {
      name: p.name,
      why: '',
      notes: p.description,
      state: 'active',
      color: p.color || (main?.color ?? ''),
      deleted: false,
      position: between(last, null) ?? '',
    });
    const from = canvasId(p.id);
    const work = [...r.tasks.values()].filter((t) => t.project_id === p.id && !t.deleted);
    const placed = work.map((t) => ({ t, at: r.placements.get(placementId(from, t.id)) }));
    const frames = framesOn(r, from);
    // Out of the topic first: a task in one can't name an area of its own.
    for (const t of work) r.edit('task', t.id, { project_id: null, interest_id: id });
    const to = ensureCanvas(r, { kind: 'interest', id });
    for (const { t, at } of placed) {
      if (!at?.rect) continue;
      r.edit('placement', placementId(to, t.id), { canvas_id: to, task_id: t.id, rect: at.rect, deleted: at.deleted });
    }
    for (const { frame } of frames) {
      r.create('frame', {
        canvas_id: to,
        name: frame.name,
        color: frame.color,
        rect: frame.rect,
        lane: frame.lane,
        deleted: false,
      });
    }
    r.edit('project', p.id, { deleted: true });
  });
  return { id, undo };
}

/** What an area holds, split by whether it's in another live area too. */
export interface Held {
  /** Topics in no other live area. */
  topics: Project[];
  /** Topics that stay in another one. */
  shared: Project[];
  /** Tasks and notes put right in it that are in another live area too. */
  sharedWork: Task[];
  /** Tasks and notes put right in it, with no topic and no other live area. */
  work: Task[];
}

export function heldBy(r: Replica, area: Interest): Held {
  const others = (areas: Interest[]) => areas.filter((a) => a.id !== area.id && a.state !== 'archived');
  const held: Held = { topics: [], shared: [], sharedWork: [], work: [] };
  for (const p of r.projects.values()) {
    if (p.deleted) continue;
    const areas = topicAreas(p, r);
    if (areas.some((a) => a.id === area.id)) (others(areas).length ? held.shared : held.topics).push(p);
  }
  for (const t of r.tasks.values()) {
    if (t.deleted || t.project_id || !ownIn(t, area.id, r)) continue;
    (others(taskAreas(t, r)).length ? held.sharedWork : held.work).push(t);
  }
  return held;
}

/**
 * Deletes an area. What's also in another one stays there. The rest moves to
 * `to`, or is deleted with it when `to` is null. Returns a way back.
 */
export function deleteArea(r: Replica, area: Interest, to: string | null): () => void {
  return r.withUndo(() => {
    const swap = (entity: 'project' | 'task', id: string, areas: Interest[]) => {
      const ids = areas.map((a) => a.id);
      const rest = ids.filter((a) => a !== area.id);
      setAreas(r, entity, id, rest.length || !to ? rest : [to]);
    };
    const gone = new Set<string>();
    for (const p of [...r.projects.values()]) {
      const areas = topicAreas(p, r);
      if (p.deleted || !areas.some((a) => a.id === area.id)) continue;
      if (areas.length === 1 && !to) {
        gone.add(p.id);
        r.edit('project', p.id, { deleted: true });
      } else swap('project', p.id, areas);
    }
    for (const t of [...r.tasks.values()]) {
      if (t.deleted) continue;
      if (t.project_id && gone.has(t.project_id)) r.edit('task', t.id, { deleted: true });
      else if (ownIn(t, area.id, r)) {
        const areas = taskAreas(t, r);
        if (areas.length === 1 && !to && !t.project_id) r.edit('task', t.id, { deleted: true });
        else if (t.project_id) setAreas(r, 'task', t.id, areas.map((a) => a.id).filter((a) => a !== area.id));
        else swap('task', t.id, areas);
      }
    }
    for (const h of [...r.habits.values()]) {
      if (!h.deleted && h.interest_id === area.id) r.edit('habit', h.id, { interest_id: to });
    }
    r.edit('interest', area.id, { deleted: true });
  });
}
