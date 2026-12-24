// The Notes page: every note he keeps, from every space and topic, in one
// list in his own order. That order is each note's `notes_position`, apart
// from `position`, so moving a note here leaves its topic's order alone.
// Notes never moved here have it empty and come first, newest first, as the
// server sorts them (sort=notes).

import { taskArchived } from './archive';
import { placeAt } from './order';
import type { Replica } from './replica.svelte';
import type { SpaceRows } from './space-items';
import { isNote, type Task } from './types';

/** Every live note that isn't archived by any route, in the page's order. */
export function pageNotes(tasks: Iterable<Task>, r: SpaceRows): Task[] {
  return [...tasks]
    .filter((t) => !t.deleted && isNote(t) && !taskArchived(t, r))
    .sort(
      (a, b) =>
        (a.notes_position < b.notes_position ? -1 : a.notes_position > b.notes_position ? 1 : 0) ||
        b.created - a.created ||
        (a.id < b.id ? 1 : a.id > b.id ? -1 : 0),
    );
}

/** Moves `id` to `index` among `notes` (the page's list, in order). */
export function moveOnNotesPage(r: Replica, notes: readonly Task[], id: string, index: number): void {
  const column = notes.map((n) => ({ id: n.id, position: n.notes_position }));
  for (const [nid, notes_position] of placeAt(column, id, index)) r.edit('task', nid, { notes_position });
}
