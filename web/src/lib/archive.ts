// What counts as archived, as on the server: work is archived when it is
// itself, or its parent task, project or interest is. Rows saved before
// this app knew of archiving have no archived_at at all: live. Archived work drops
// out of everyday views but stays editable, searchable and counted.

import type { Interest, Project, Task } from './types';

/** The rows archive depends on, as the replica keeps them. */
export interface ArchiveRows {
  readonly tasks: ReadonlyMap<string, Task>;
  readonly projects: ReadonlyMap<string, Project>;
  readonly interests: ReadonlyMap<string, Interest>;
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

/** Archived itself, or with its interest. */
export function projectArchived(p: Project, r: ArchiveRows): boolean {
  if (p.archived_at != null) return true;
  return !!p.interest_id && r.interests.get(p.interest_id)?.state === 'archived';
}

/** Archived itself or with its parent: hidden even on its own project's page. */
export function ownArchived(t: Task, r: ArchiveRows): boolean {
  if (t.archived_at != null) return true;
  const parent = t.parent_id ? r.tasks.get(t.parent_id) : undefined;
  return !!parent && parent.archived_at != null;
}

/** Archived by any route: itself, its parent, or its project or interest. */
export function taskArchived(t: Task, r: ArchiveRows): boolean {
  if (ownArchived(t, r)) return true;
  const homes = [t];
  const parent = t.parent_id ? r.tasks.get(t.parent_id) : undefined;
  if (parent) homes.push(parent);
  for (const h of homes) {
    const project = h.project_id ? r.projects.get(h.project_id) : undefined;
    if (project && !project.deleted) {
      if (projectArchived(project, r)) return true;
    } else if (h.interest_id && r.interests.get(h.interest_id)?.state === 'archived') {
      return true;
    }
  }
  return false;
}
