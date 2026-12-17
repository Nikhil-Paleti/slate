// Notes on projects and interests: links, ideas and references that aren't
// work to do. Each note is its own row, on exactly one project or interest,
// so they never show in task lists, on the board or in the hours. Pinned
// notes come first, then the person's order in `position`, as on the server.

import { between } from './order';
import type { Replica } from './replica.svelte';
import type { Note } from './types';

/** Whose notes: a project's or an interest's. */
export type NoteOwner = { project_id: string } | { interest_id: string };

/** The server's longest link. */
export const MAX_URL = 2000;

function owns(owner: NoteOwner, n: Note): boolean {
  return 'project_id' in owner ? n.project_id === owner.project_id : n.interest_id === owner.interest_id;
}

function byPinAndPosition(a: Note, b: Note): number {
  if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
  if (a.position !== b.position) return a.position < b.position ? -1 : 1;
  return a.created - b.created || (a.id < b.id ? -1 : 1);
}

/** A project's or an interest's live notes, pinned first, then in order. */
export function notesOf(notes: Iterable<Note>, owner: NoteOwner): Note[] {
  return [...notes].filter((n) => !n.deleted && owns(owner, n)).sort(byPinAndPosition);
}

/** How many of these notes aren't done. */
export function openCount(list: readonly Note[]): number {
  return list.filter((n) => !n.done).length;
}

/**
 * A link as typed, ready to save: '' for none, `https://` added to a bare
 * address, or null when the server wouldn't take it.
 */
export function linkOf(typed: string): string | null {
  const t = typed.trim();
  if (!t) return '';
  const url = /^https?:\/\//i.test(t) ? t : `https://${t}`;
  const rest = url.replace(/^https?:\/\//i, '');
  if (!rest || rest.startsWith('/') || url.length > MAX_URL) return null;
  if (/[\s<>"'`\\]/.test(url) || [...url].some((c) => c.charCodeAt(0) < 32 || c.charCodeAt(0) === 127)) return null;
  return url;
}

/** Adds a note at the end of `list` (the owner's notes). Returns its id, or null for no text or a bad link. */
export function addNote(r: Replica, owner: NoteOwner, text: string, url: string, list: readonly Note[]): string | null {
  const t = text.trim();
  const link = linkOf(url);
  if (!t || link === null) return null;
  const last = list.reduce((max, n) => (n.position > max ? n.position : max), '');
  return r.create('note', {
    ...owner,
    text: t,
    url: link,
    done: false,
    pinned: false,
    position: between(last, null) ?? `${last}i`,
  });
}

export function toggleNote(r: Replica, n: Note): void {
  r.edit('note', n.id, { done: !n.done });
}

export function pinNote(r: Replica, n: Note, pinned: boolean): void {
  if (n.pinned !== pinned) r.edit('note', n.id, { pinned });
}

/**
 * New text and link. Empty text leaves the text as it was; a link the server
 * wouldn't take leaves the link. Returns false when the link was refused.
 */
export function editNote(r: Replica, n: Note, text: string, url: string): boolean {
  const fields: Partial<Note> = {};
  const t = text.trim();
  if (t && t !== n.text) fields.text = t;
  const link = linkOf(url);
  if (link !== null && link !== n.url) fields.url = link;
  r.edit('note', n.id, fields);
  return link !== null;
}

export function removeNote(r: Replica, n: Note): void {
  r.edit('note', n.id, { deleted: true });
}

export function restoreNote(r: Replica, n: Note): void {
  r.edit('note', n.id, { deleted: false });
}

/**
 * Makes a backlog task from a note, as the server's note-to-task does: its
 * text as the title, its link as the description, in the note's project (and
 * that project's space) or under its interest in `spaceId`. The note goes.
 * Returns the task's id, or null when there's no space to put it in.
 */
export function noteToTask(r: Replica, n: Note, spaceId: string | null): string | null {
  const project = n.project_id ? r.projects.get(n.project_id) : undefined;
  const space = project ? project.space_id : spaceId;
  if (!space) return null;
  const id = r.create('task', {
    space_id: space,
    ...(project ? { project_id: project.id } : { interest_id: n.interest_id }),
    title: n.text,
    description: n.url,
    status: 'backlog',
  });
  removeNote(r, n);
  return id;
}

/** Takes back noteToTask: the task goes and the note comes back. */
export function undoNoteToTask(r: Replica, n: Note, taskId: string): void {
  r.edit('task', taskId, { deleted: true });
  restoreNote(r, n);
}
