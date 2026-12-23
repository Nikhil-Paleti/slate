// What counts as archived, as on the server: work is archived when it is
// itself, or its parent task or topic is, or every space it's in is. Rows saved before
// this app knew of archiving have no archived_at at all: live. Archived work drops
// out of everyday views but stays editable, searchable and counted.

import { taskSpaces, topicSpaces, type SpaceRows } from './space-items';
import type { Topic, Task } from './types';

/** The rows archive depends on, as the replica keeps them. */
export interface ArchiveRows extends SpaceRows {
  readonly tasks: ReadonlyMap<string, Task>;
}

/** Whether done or canceled: the statuses that close tasks and topics alike. */
export function closedStatus(status: string | null): boolean {
  return status === 'done' || status === 'canceled';
}

/**
 * When work closed: its status's clock, or for rows this device kept from
 * before it learned that, when it was done or last changed.
 */
export function closedAt(w: { status: string | null; closed?: number | null; completed?: number | null; updated: number }): number | null {
  if (!closedStatus(w.status)) return null;
  return w.closed ?? w.completed ?? w.updated;
}

/** Archived itself, or with every space it's in. */
export function topicArchived(p: Topic, r: SpaceRows): boolean {
  return p.archived_at != null || topicSpaces(p, r)[0]?.state === 'archived';
}

/** Archived itself or with its parent: hidden even on its own topic's page. */
export function ownArchived(t: Task, r: ArchiveRows): boolean {
  if (t.archived_at != null) return true;
  const parent = t.parent_id ? r.tasks.get(t.parent_id) : undefined;
  return !!parent && parent.archived_at != null;
}

/** Archived by any route: itself, its parent, its topic, or every space it's in. */
export function taskArchived(t: Task, r: ArchiveRows): boolean {
  if (ownArchived(t, r)) return true;
  const homes = [t];
  const parent = t.parent_id ? r.tasks.get(t.parent_id) : undefined;
  if (parent) homes.push(parent);
  for (const h of homes) {
    const topic = h.topic_id ? r.topics.get(h.topic_id) : undefined;
    if (topic && !topic.deleted && topic.archived_at != null) return true;
    // The main space comes first, and is archived only when they all are.
    if (taskSpaces(h, r)[0]?.state === 'archived') return true;
  }
  return false;
}
