// Closing a space or a topic he's finished with, and reopening it when
// there's more to do. Closed, it leaves the sidebar and the lists with
// everything in it, and nothing in it changes: open tasks are still open
// when it's back. In the data a closed topic is done and archived, and a
// closed space is archived. One that's only done, or only archived, as older
// versions and the terminal could leave it, counts as closed too.

import { taskSpaces, topicSpaces, type SpaceRows } from './space-items';
import { closedAt, closedStatus, ownArchived, topicArchived } from './archive';
import { setSpaceState } from './spaces';
import type { Replica } from './replica.svelte';
import { isNote, type Space, type Topic, type TopicStatus, type Task } from './types';

/** What an open topic can be. */
export const OPEN_STATUSES = ['planned', 'active', 'paused'] as const satisfies readonly TopicStatus[];

/** Whether a topic is closed: itself, or with every space it's in. */
export function topicClosed(p: Topic, r: SpaceRows): boolean {
  return closedStatus(p.status) || topicArchived(p, r);
}

/** When a topic was closed itself; null when it's open, or closed only with its spaces. */
export function topicClosedAt(p: Topic): number | null {
  return p.archived_at ?? closedAt(p);
}

/** Closes a topic, in every space it's in. Returns a way back. */
export function closeTopic(r: Replica, p: Topic, now = Date.now()): () => void {
  return r.withUndo(() => {
    const fields: Partial<Topic> = {};
    if (!closedStatus(p.status)) fields.status = 'done';
    if (p.archived_at == null) fields.archived_at = now;
    r.edit('topic', p.id, fields);
  });
}

/** Undoes what closed the topic itself. */
function openTopic(r: Replica, p: Topic): void {
  const fields: Partial<Topic> = {};
  if (closedStatus(p.status)) fields.status = 'active';
  if (p.archived_at != null) fields.archived_at = null;
  if (Object.keys(fields).length) r.edit('topic', p.id, fields);
}

/** What reopening did: the space it had to open too, if any, and a way back. */
export interface Reopened {
  space: Space | null;
  undo: () => void;
}

/**
 * Reopens a topic. When every space it's in is closed it would still be out
 * of sight, so its main space opens with it.
 */
export function reopenTopic(r: Replica, p: Topic): Reopened {
  const main = topicSpaces(p, r)[0];
  const space = main?.state === 'archived' ? main : null;
  const undo = r.withUndo(() => {
    openTopic(r, p);
    if (space) setSpaceState(r, space, 'active');
  });
  return { space, undo };
}

/** Closes a space. What's in another open one stays there. Returns a way back. */
export function closeSpace(r: Replica, i: Space): () => void {
  return r.withUndo(() => setSpaceState(r, i, 'archived'));
}

/** Reopens a space as active, with what closed along with it. */
export function reopenSpace(r: Replica, i: Space): () => void {
  return r.withUndo(() => setSpaceState(r, i, 'active'));
}

/**
 * Reopens the topic and the space a new task went in, when they're closed:
 * it would be out of sight from the start. A note is for keeping, so it
 * leaves them closed. Returns the names of what it reopened, and a way back.
 * The server does the same for a task made in the terminal or by an agent.
 */
export function reopenHome(r: Replica, t: Task): { names: string[]; undo: () => void } {
  const names: string[] = [];
  const undo = r.withUndo(() => {
    if (isNote(t) || closedStatus(t.status) || ownArchived(t, r)) return;
    const topic = t.topic_id ? r.topics.get(t.topic_id) : undefined;
    if (topic && !topic.deleted && topicClosedAt(topic) !== null) {
      openTopic(r, topic);
      names.push(topic.name);
    }
    // The main space is closed only when every one it's in is.
    const main = taskSpaces(t, r)[0];
    if (main?.state === 'archived') {
      setSpaceState(r, main, 'active');
      names.push(main.name);
    }
  });
  return { names, undo };
}
