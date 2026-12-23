// What the screens do to topics and their spaces, past
// a single field: a new topic in its spaces, a topic turned into a space, a
// topic dragged between spaces, and a space deleted with somewhere for its
// work to go. Each returns a way back.

import { newTopic } from './actions';
import { liveTopic, ownIn, setSpaces, taskSpaces, topicSpaces } from './space-items';
import { canvasId, ensureCanvas, framesOn, placementId } from './canvas';
import { between, placeAt } from './order';
import type { Replica } from './replica.svelte';
import type { Entity, Kept, Rows, Space, Topic, Task } from './types';

/** A new topic at the end of the list, in these spaces, the main one first. Null with no name or no space. */
export function createTopic(r: Replica, name: string, spaces: readonly string[], description = ''): string | null {
  if (!spaces.length) return null;
  const all = [...r.topics.values()].sort((a, b) => (a.position < b.position ? -1 : 1));
  const id = newTopic(r, name, all);
  if (id) setSpaces(r, 'topic', id, spaces);
  if (id && description.trim()) r.edit('topic', id, { description });
  return id;
}

/** Whether a topic was made before every topic had a space, or lost its last one. */
export function unsorted(p: Topic, r: Replica): boolean {
  return !topicSpaces(p, r).length;
}

/** Puts topics that have no space into one. */
export function putInSpace(r: Replica, ids: readonly string[], space: string): () => void {
  return r.withUndo(() => {
    for (const id of ids) setSpaces(r, 'topic', id, [space]);
  });
}

/**
 * Moves a topic from one of its spaces to another, keeping the rest and which
 * one is main; `index` is its place among the topics shown there, `shown`.
 */
export function moveTopic(
  r: Replica,
  id: string,
  from: string | null,
  to: string,
  shown: readonly Topic[] = [],
  index?: number,
): () => void {
  return r.withUndo(() => {
    const p = r.topics.get(id);
    if (!p) return;
    const now = topicSpaces(p, r).map((a) => a.id);
    if (from !== to) {
      const next = now.includes(to) ? now.filter((a) => a !== from) : now.map((a) => (a === from ? to : a));
      setSpaces(r, 'topic', id, next.includes(to) ? next : [...next, to]);
    }
    if (index === undefined) return;
    for (const [pid, position] of placeAt(shown, id, index)) r.edit('topic', pid, { position });
  });
}

/**
 * Turns a topic into a space of its own: its tasks, notes and canvas move
 * right into it, and the topic goes away. Returns the space and a way back.
 */
export function makeSpace(r: Replica, p: Topic): { id: string; undo: () => void } {
  let id = '';
  const undo = r.withUndo(() => {
    const main = topicSpaces(p, r)[0];
    const last =
      [...r.spaces.values()]
        .filter((i) => !i.deleted)
        .map((i) => i.position)
        .sort()
        .at(-1) ?? '';
    id = r.create('space', {
      name: p.name,
      why: '',
      notes: p.description,
      state: 'active',
      color: p.color || (main?.color ?? ''),
      deleted: false,
      position: between(last, null) ?? '',
    });
    const from = canvasId(p.id);
    const work = [...r.tasks.values()].filter((t) => t.topic_id === p.id && !t.deleted);
    const placed = work.map((t) => ({ t, at: r.placements.get(placementId(from, t.id)) }));
    const frames = framesOn(r, from);
    // Out of the topic first: a task in one can't name a space of its own.
    for (const t of work) r.edit('task', t.id, { topic_id: null, space_id: id });
    const to = ensureCanvas(r, { kind: 'space', id });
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
    r.edit('topic', p.id, { deleted: true });
  });
  return { id, undo };
}

/** What a space holds, split by whether it's in another live space too. */
export interface Held {
  /** Topics in no other live space. */
  topics: Topic[];
  /** Topics that stay in another one. */
  shared: Topic[];
  /** Tasks and notes put right in it that are in another live space too. */
  sharedWork: Task[];
  /** Tasks and notes put right in it, with no topic and no other live space. */
  work: Task[];
}

export function heldBy(r: Replica, space: Space): Held {
  const others = (spaces: Space[]) => spaces.filter((a) => a.id !== space.id && a.state !== 'archived');
  const held: Held = { topics: [], shared: [], sharedWork: [], work: [] };
  for (const p of r.topics.values()) {
    if (p.deleted) continue;
    const spaces = topicSpaces(p, r);
    if (spaces.some((a) => a.id === space.id)) (others(spaces).length ? held.shared : held.topics).push(p);
  }
  for (const t of r.tasks.values()) {
    if (t.deleted || liveTopic(t, r) || !ownIn(t, space.id, r)) continue;
    (others(taskSpaces(t, r)).length ? held.sharedWork : held.work).push(t);
  }
  return held;
}

/** The most changes a space keeps (MAX_REMOVED in src/model.rs). */
const MAX_REMOVED = 10_000;

/** The fields of the work in a space that deleting it changes, by the kind of row (src/model.rs). */
const MOVES: Partial<Record<Entity, string[]>> = {
  topic: ['deleted', 'space_id'],
  task: ['deleted', 'space_id', 'topic_id'],
  habit: ['space_id'],
  spaceitem: ['deleted'],
  placement: ['deleted'],
};

/**
 * Deletes a space. What's also in another one stays there. The rest moves to
 * `to`, or is deleted with it when `to` is null. The space keeps what this
 * changed, so any device or agent can undo it. Returns a way back.
 */
export function deleteSpace(r: Replica, space: Space, to: string | null): () => void {
  const changes = r.changesOf(() => clearSpace(r, space, to)).filter(([entity, , field]) => MOVES[entity]?.includes(field));
  r.edit('space', space.id, { removed: changes.length > MAX_REMOVED ? null : changes, deleted: true });
  return () => restoreSpace(r, space.id);
}

/** The topic, task or habit a kept change is about: its own row, or the one a space item or a place on a canvas belongs to. */
function ownerOf(r: Replica, [entity, id]: Kept): { entity: 'topic' | 'task' | 'habit'; id: string } | null {
  if (entity === 'topic' || entity === 'task' || entity === 'habit') return { entity, id };
  if (entity === 'spaceitem') {
    const item = r.spaceitems.get(id);
    if (item?.topic_id) return { entity: 'topic', id: item.topic_id };
    return item?.task_id ? { entity: 'task', id: item.task_id } : null;
  }
  const task = entity === 'placement' ? r.placements.get(id)?.task_id : null;
  return task ? { entity: 'task', id: task } : null;
}

/**
 * Brings a deleted space back with what its delete moved or deleted, as it
 * was before. What was moved, deleted or brought back since is left as it
 * is; other edits stay either way. The server does the same (`restore_in` in
 * src/space_moves.rs).
 */
export function restoreSpace(r: Replica, id: string): void {
  const space = r.spaces.get(id);
  if (!space?.deleted) return;
  const at = r.clockOf('space', id, 'deleted') ?? '';
  const works = new Map<string, Kept[]>();
  for (const k of space.removed ?? []) {
    const owner = ownerOf(r, k);
    if (!owner) continue;
    const key = `${owner.entity}/${owner.id}`;
    works.set(key, [...(works.get(key) ?? []), k]);
  }
  r.edit('space', id, { deleted: false });

  const same = ([entity, row, field, was, now]: Kept): boolean => {
    const value = (r.table(entity).get(row) as unknown as Record<string, unknown> | undefined)?.[field];
    if (value !== now) return false;
    // Work deleted again since, after it was brought back by itself, was meant to go: the clock tells.
    if (field === 'deleted' && (entity === 'topic' || entity === 'task')) return (r.clockOf(entity, row, field) ?? '') <= at;
    // Its topic, deleted before the space was, has come back: a task in one has no space of its own.
    return !(entity === 'task' && field === 'space_id' && was && liveTopic(r.tasks.get(row)!, r));
  };
  // The last first, so a task is back in no space of its own before it's back in its topic.
  for (const kept of [...works.values()].reverse()) {
    if (!kept.every(same)) continue;
    for (const [entity, row, field, was] of [...kept].reverse()) {
      r.edit(entity, row, { [field]: was } as Partial<Rows[Entity]>);
    }
    // It takes its card off the canvas of the space it went to.
    const went = kept.find(([entity, , field]) => entity === 'task' && field === 'space_id');
    const task = went && r.tasks.get(went[1]);
    if (!task || typeof went[4] !== 'string' || ownIn(task, went[4], r)) continue;
    const place = placementId(canvasId(went[4]), task.id);
    if (r.placements.get(place)?.deleted === false) r.edit('placement', place, { deleted: true });
  }
  r.edit('space', id, { removed: null });
}

/** Moves or deletes everything in a space that's about to go. */
function clearSpace(r: Replica, space: Space, to: string | null): void {
  const swap = (entity: 'topic' | 'task', id: string, spaces: Space[]) => {
    const ids = spaces.map((a) => a.id);
    const rest = ids.filter((a) => a !== space.id);
    setSpaces(r, entity, id, rest.length || !to ? rest : [to]);
  };
  const gone = new Set<string>();
  for (const p of [...r.topics.values()]) {
    const spaces = topicSpaces(p, r);
    if (p.deleted || !spaces.some((a) => a.id === space.id)) continue;
    if (spaces.length === 1 && !to) {
      gone.add(p.id);
      r.edit('topic', p.id, { deleted: true });
    } else swap('topic', p.id, spaces);
  }
  for (const t of [...r.tasks.values()]) {
    if (t.deleted) continue;
    if (t.topic_id && gone.has(t.topic_id)) {
      // One that was put in another space too leaves the topic, and stays there.
      const rest = (r.moreSpaces.get(t.id) ?? []).filter((id) => id !== space.id && r.spaces.get(id)?.deleted === false);
      if (rest.length) {
        r.edit('task', t.id, { topic_id: null });
        setSpaces(r, 'task', t.id, rest);
      } else r.edit('task', t.id, { deleted: true });
    }
    else if (ownIn(t, space.id, r)) {
      const spaces = taskSpaces(t, r);
      if (spaces.length === 1 && !to && !liveTopic(t, r)) r.edit('task', t.id, { deleted: true });
      else if (liveTopic(t, r)) setSpaces(r, 'task', t.id, spaces.map((a) => a.id).filter((a) => a !== space.id));
      else swap('task', t.id, spaces);
    }
  }
  for (const h of [...r.habits.values()]) {
    if (!h.deleted && h.space_id === space.id) r.edit('habit', h.id, { space_id: to });
  }
}
