// What the ⌘K palette finds: tasks by id, title,
// description, checklist or time notes,
// and the commands that move around the app. Plain functions so the
// matching is easy to test.

import type { Command, MenuItem } from 'mica';
import { tap } from './habits';
import { toggleArchive } from './put-away';
import { STATE_NAMES, createSpace } from './spaces';
import { hasPointer } from './keyboard.svelte';
import { quoted } from './names';
import { copyId } from './share';
import { readShortId } from './short-id';
import type { Screen } from './screen.svelte';
import type { Task } from './types';
import type { Filters } from './filters';

const fold = (s: string) => s.toLowerCase();

/** Whether every word of the query is somewhere in the text. */
export function matches(text: string, query: string): boolean {
  const low = fold(text);
  return fold(query)
    .split(/\s+/)
    .filter(Boolean)
    .every((w) => low.includes(w));
}

export interface Found {
  task: Task;
  /** The id to show beside it: its own, or the old one that was typed. */
  key: string;
}

/** How much of a random id has to be typed before it finds its task: fewer characters turn up in many. */
const ID_START = 3;

/**
 * Tasks with every word of the query in their title or old id (PER-12), or
 * whose id it is or starts: a whole id first, then titles that start
 * with it, then the rest, newest first. With `moreOf`, a task whose
 * other text (its description, checklist and time notes) holds every word
 * comes after those.
 */
export function searchTasks(tasks: Iterable<Task>, query: string, limit = 20, moreOf?: (i: Task) => string): Found[] {
  const q = query.trim();
  if (!q) return [];
  const exact = fold(q);
  const whole = readShortId(q);
  const scored: { f: Found; score: number }[] = [];
  for (const task of tasks) {
    if (task.deleted) continue;
    const old = task.old_id ?? '';
    const byOld = old && fold(old) === exact;
    let score: number;
    if (byOld || (whole && task.short_id === whole)) score = 0;
    else if (fold(task.title).startsWith(exact)) score = 1;
    else if (matches(`${old} ${task.title}`, q) || (exact.length >= ID_START && task.short_id?.startsWith(exact))) score = 2;
    else if (moreOf && matches(`${old} ${task.title} ${moreOf(task)}`, q)) score = 3;
    else continue;
    scored.push({ f: { task, key: byOld ? old : (task.short_id ?? old) }, score });
  }
  scored.sort((a, b) => a.score - b.score || b.f.task.updated - a.f.task.updated);
  return scored.slice(0, limit).map((s) => s.f);
}

/** Each task's text beyond its title: description, checklist items and time notes. */
export function taskText(
  tasks: Iterable<Task>,
  checkitems: Iterable<{ task_id: string | null; text: string; deleted: boolean }>,
  timeentries: Iterable<{ task_id: string | null; note: string; deleted: boolean }>,
): Map<string, string> {
  const out = new Map<string, string[]>();
  const add = (id: string | null, text: string) => {
    if (!id || !text) return;
    const list = out.get(id);
    if (list) list.push(text);
    else out.set(id, [text]);
  };
  for (const t of tasks) if (!t.deleted) add(t.id, t.description);
  for (const c of checkitems) if (!c.deleted) add(c.task_id, c.text);
  for (const e of timeentries) if (!e.deleted) add(e.task_id, e.note);
  return new Map([...out].map(([id, list]) => [id, list.join('\n')]));
}

export type { Command };

/** The shortcut for each thing slate creates, as shown in the New menu and the palette. */
export const CREATE_KEYS = { card: ['C'], topic: ['N', 'T'], space: ['N', 'S'], habit: ['N', 'H'] } as const;

/** The global New menu: what slate creates, most common first, with its
 * shortcut on a device with a keyboard. On a touch screen the keys would read
 * as part of each label, so they are left out. */
export function newMenu(ui: Screen['ui']): MenuItem[] {
  const keys = (k: readonly string[]) => (hasPointer() ? [...k] : undefined);
  return [
    { label: 'Card', keys: keys(CREATE_KEYS.card), onselect: () => (ui.adding = '') },
    { label: 'Topic', keys: keys(CREATE_KEYS.topic), onselect: () => ui.create('topic') },
    { label: 'Space', keys: keys(CREATE_KEYS.space), onselect: () => ui.create('space') },
    { label: 'Habit', keys: keys(CREATE_KEYS.habit), onselect: () => ui.create('habit') },
  ];
}

/** Filters worth a command of their own: the Inbox with just these on. */
const INBOX_WITH: { id: string; label: string; filters: Filters }[] = [
  { id: 'no_space', label: 'No space', filters: { space: ['none'] } },
  { id: 'in_progress', label: 'In progress', filters: { status: ['in_progress'] } },
  { id: 'due_soon', label: 'Due soon', filters: { due: ['late', 'week'] } },
];

/** The task M and the move commands act on: the open one, else the highlighted row. */
export function targetTask(screen: Screen): Task | undefined {
  const tasks = screen.session.replica.tasks;
  for (const id of [screen.ui.open, screen.ui.highlighted]) {
    const t = id ? tasks.get(id) : undefined;
    if (t && !t.deleted) return t;
  }
  return undefined;
}

/**
 * Everything the palette can do besides opening a task, grouped as the
 * palette lists them. With a query that names no space, one more row
 * makes it a space.
 */
export function commands(screen: Screen, newCard: (text: string) => void, query = ''): Command[] {
  const ui = screen.ui;
  const out: Command[] = [
    { id: 'new', label: 'Create card', group: 'Create', keywords: 'task note', keys: [...CREATE_KEYS.card], run: () => newCard('') },
    { id: 'new-topic', label: 'Create topic', group: 'Create', keys: [...CREATE_KEYS.topic], run: () => ui.create('topic') },
    {
      id: 'new-space',
      label: 'Create space',
      group: 'Create',
      keys: [...CREATE_KEYS.space],
      run: () => ui.create('space'),
    },
    { id: 'new-habit', label: 'Create habit', group: 'Create', keys: [...CREATE_KEYS.habit], run: () => ui.create('habit') },
  ];
  const replica = screen.session.replica;
  const name = query.trim();
  if (name && !screen.spaces.some((i) => i.name.toLowerCase() === name.toLowerCase())) {
    const make = (active: boolean) => () => {
      const made = createSpace(replica, replica.spaces.values(), name, '', active);
      if (made) ui.showSpace(made.id);
    };
    out.push({
      id: 'new-space-named',
      label: `New space “${name}”`,
      group: 'Create',
      keywords: query,
      hint: 'Starts active',
      run: make(true),
      actions: [{ modifier: 'shift', label: 'Add to Someday', run: make(false) }],
    });
  }
  const task = targetTask(screen);
  if (task) {
    const name = quoted(task);
    const id = task.short_id ?? task.old_id;
    out.push(
      { id: 'move-topic', label: `Move ${name} to topic…`, group: 'Card', keys: ['M'], run: () => (ui.moving = true) },
      {
        id: 'archive-task',
        label: `${task.archived_at == null ? 'Archive' : 'Unarchive'} ${name}`,
        group: 'Card',
        keys: ['E'],
        run: () => toggleArchive(screen, task),
      },
    );
    if (id) out.push({ id: 'copy-id', label: `Copy ID of ${name}`, group: 'Card', detail: id, run: () => void copyId(id).then(() => ui.say(`Copied ${id}`)) });
  }
  const go = (c: Omit<Command, 'group'>) => out.push({ ...c, group: 'Go to' });
  go({ id: 'view-inbox', label: 'Go to Inbox', run: () => ui.showInbox() });
  for (const { id, label, filters } of INBOX_WITH)
    go({ id: `view-${id}`, label: `Go to Inbox: ${label}`, run: () => (ui.showInbox(), screen.filter(filters)) });
  go({ id: 'habits', label: 'Go to Habits', run: () => ui.showHabits() });
  go({ id: 'spaces', label: 'Go to Spaces', run: () => ui.showSpaces() });
  go({ id: 'archive', label: 'Go to Archive', run: () => ui.showArchive() });
  go({ id: 'notes', label: 'Go to Notes', run: () => ui.showNotes() });
  go({ id: 'review', label: 'Go to Review', run: () => ui.showReview() });
  for (const i of screen.spaces)
    go({
      id: `space-${i.id}`,
      label: `Open space ${i.name}`,
      hint: STATE_NAMES[i.state],
      run: () => ui.showSpace(i.id),
    });
  const closed = new Set(screen.closedTopics);
  for (const p of new Set([...screen.topics, ...closed]))
    go({ id: `topic-${p.id}`, label: `Open topic ${p.name}`, hint: closed.has(p) ? 'Closed' : undefined, run: () => ui.showTopic(p.id) });
  for (const h of screen.habits) {
    if (screen.habitStats.get(h.id)?.today.done) continue;
    out.push({
      id: `tick-${h.id}`,
      label: `Tick ${h.name} for today`,
      group: 'Habits',
      run: () => tap(screen.session.replica, h, screen.day),
    });
  }
  const view = (c: Omit<Command, 'group'>) => out.push({ ...c, group: 'View' });
  view({ id: 'list', label: 'Show as list', keys: ['L'], run: () => ui.showAs('list') });
  view({ id: 'board', label: 'Show as board', keys: ['B'], run: () => ui.showAs('board') });
  view({ id: 'group-status', label: 'Group by status', run: () => screen.group('status') });
  view({ id: 'group-priority', label: 'Group by priority', run: () => screen.group('priority') });
  view({ id: 'menu', label: ui.menuCollapsed ? 'Open out the left menu' : 'Fold the left menu to icons', keywords: 'sidebar side bar navigation', keys: ['['], run: () => ui.toggleMenu() });
  view({ id: 'details', label: ui.detailsHidden ? 'Show the details beside a card' : 'Hide the details beside a card', keywords: 'side bar panel', keys: [']'], run: () => ui.toggleDetails() });
  view({
    id: 'key-hints',
    label: ui.keyHints ? 'Hide keyboard hints' : 'Show keyboard hints',
    keys: ['?'],
    run: () => (ui.keyHints = !ui.keyHints),
  });
  if (screen.labels.length)
    out.push({ id: 'edit-labels', label: 'Edit labels', group: 'Settings', keywords: 'rename delete tag', run: () => (ui.ask = { kind: 'labels' }) });
  out.push({ id: 'settings', label: 'Open settings', group: 'Settings', run: () => (ui.settings = 'spaces') });
  return out;
}
