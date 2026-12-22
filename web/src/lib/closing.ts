// Closing an area or a topic he's finished with, and reopening it when
// there's more to do. Closed, it leaves the sidebar and the lists with
// everything in it, and nothing in it changes: open tasks are still open
// when it's back. In the data a closed topic is done and archived, and a
// closed area is archived. One that's only done, or only archived, as older
// versions and the terminal could leave it, counts as closed too.

import { topicAreas, type AreaRows } from './areas';
import { closedAt, closedStatus, projectArchived } from './archive';
import { setInterestState } from './interests';
import type { Replica } from './replica.svelte';
import type { Interest, Project, ProjectStatus } from './types';

/** What an open topic can be. */
export const OPEN_STATUSES = ['planned', 'active', 'paused'] as const satisfies readonly ProjectStatus[];

/** Whether a topic is closed: itself, or with every area it's in. */
export function topicClosed(p: Project, r: AreaRows): boolean {
  return closedStatus(p.status) || projectArchived(p, r);
}

/** When a topic was closed itself; null when it's open, or closed only with its areas. */
export function topicClosedAt(p: Project): number | null {
  return p.archived_at ?? closedAt(p);
}

/** Closes a topic, in every area it's in. Returns a way back. */
export function closeTopic(r: Replica, p: Project, now = Date.now()): () => void {
  return r.withUndo(() => {
    const fields: Partial<Project> = {};
    if (!closedStatus(p.status)) fields.status = 'done';
    if (p.archived_at == null) fields.archived_at = now;
    r.edit('project', p.id, fields);
  });
}

/** What reopening did: the area it had to open too, if any, and a way back. */
export interface Reopened {
  area: Interest | null;
  undo: () => void;
}

/**
 * Reopens a topic. When every area it's in is closed it would still be out
 * of sight, so its main area opens with it.
 */
export function reopenTopic(r: Replica, p: Project): Reopened {
  const main = topicAreas(p, r)[0];
  const area = main?.state === 'archived' ? main : null;
  const undo = r.withUndo(() => {
    const fields: Partial<Project> = {};
    if (closedStatus(p.status)) fields.status = 'active';
    if (p.archived_at != null) fields.archived_at = null;
    if (Object.keys(fields).length) r.edit('project', p.id, fields);
    if (area) setInterestState(r, area, 'active');
  });
  return { area, undo };
}

/** Closes an area. What's in another open one stays there. Returns a way back. */
export function closeArea(r: Replica, i: Interest): () => void {
  return r.withUndo(() => setInterestState(r, i, 'archived'));
}

/** Reopens an area as active, with what closed along with it. */
export function reopenArea(r: Replica, i: Interest): () => void {
  return r.withUndo(() => setInterestState(r, i, 'active'));
}
