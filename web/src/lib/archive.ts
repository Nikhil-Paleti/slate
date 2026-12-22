// What counts as archived, as on the server: work is archived when it is
// itself, or its parent task or topic is, or every area it's in is. Rows saved before
// this app knew of archiving have no archived_at at all: live. Archived work drops
// out of everyday views but stays editable, searchable and counted.

import { taskAreas, topicAreas, type AreaRows } from './areas';
import type { Project, Task } from './types';

/** The rows archive depends on, as the replica keeps them. */
export interface ArchiveRows extends AreaRows {
  readonly tasks: ReadonlyMap<string, Task>;
}

/** Whether done or canceled: the statuses that close tasks and projects alike. */
export function closedStatus(status: string): boolean {
  return status === 'done' || status === 'canceled';
}

/**
 * When work closed: its status's clock, or for rows this device kept from
 * before it learned that, when it was done or last changed.
 */
export function closedAt(w: { status: string; closed?: number | null; completed?: number | null; updated: number }): number | null {
  if (!closedStatus(w.status)) return null;
  return w.closed ?? w.completed ?? w.updated;
}

/** Archived itself, or with every area it's in. */
export function projectArchived(p: Project, r: AreaRows): boolean {
  return p.archived_at != null || topicAreas(p, r)[0]?.state === 'archived';
}

/** Archived itself or with its parent: hidden even on its own project's page. */
export function ownArchived(t: Task, r: ArchiveRows): boolean {
  if (t.archived_at != null) return true;
  const parent = t.parent_id ? r.tasks.get(t.parent_id) : undefined;
  return !!parent && parent.archived_at != null;
}

/** Archived by any route: itself, its parent, its topic, or every area it's in. */
export function taskArchived(t: Task, r: ArchiveRows): boolean {
  if (ownArchived(t, r)) return true;
  const homes = [t];
  const parent = t.parent_id ? r.tasks.get(t.parent_id) : undefined;
  if (parent) homes.push(parent);
  for (const h of homes) {
    const project = h.project_id ? r.projects.get(h.project_id) : undefined;
    if (project && !project.deleted && project.archived_at != null) return true;
    // The main area comes first, and is archived only when they all are.
    if (taskAreas(h, r)[0]?.state === 'archived') return true;
  }
  return false;
}
