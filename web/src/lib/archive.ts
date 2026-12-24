// What counts as archived, as on the server: work is archived when it is
// itself, or its topic is, or every space it's in is. Rows saved before
// this app knew of archiving have no archived_at at all: live. Archived work drops
// out of everyday views but stays editable, searchable and counted.

import { taskSpaces, topicSpaces, type SpaceRows } from './space-items';
import type { Topic, Task } from './types';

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

/** Archived by any route: itself, its topic, or every space it's in. */
export function taskArchived(t: Task, r: SpaceRows): boolean {
  if (t.archived_at != null) return true;
  const topic = t.topic_id ? r.topics.get(t.topic_id) : undefined;
  if (topic && !topic.deleted && topic.archived_at != null) return true;
  // The main space comes first, and is archived only when they all are.
  return taskSpaces(t, r)[0]?.state === 'archived';
}
