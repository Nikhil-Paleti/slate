// What the ⌘K palette finds: tasks across every space by key, title,
// description, checklist or time notes,
// and the commands that move around the app. Plain functions so the
// matching is easy to test.

import type { Command, MenuItem } from 'mica';
import { tap } from './habits';
import { toggleArchive } from './put-away';
import { STATE_NAMES, createInterest } from './interests';
import { hasPointer } from './keyboard.svelte';
import { stopTask, stopTimer, toggleTimer } from './time';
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
  key: string;
}

/**
 * Tasks whose key or title holds every word of the query: an exact key
 * first, then titles that start with it, then the rest, newest first.
 * With `moreOf`, a task whose other text (its description, checklist and
 * time notes) holds every word comes after those.
 */
export function searchTasks(
  tasks: Iterable<Task>,
  keyOf: (i: Task) => string,
  query: string,
  limit = 20,
  moreOf?: (i: Task) => string,
): Found[] {
  const q = query.trim();
  if (!q) return [];
  const exact = fold(q);
  const scored: { f: Found; score: number }[] = [];
  for (const task of tasks) {
    if (task.deleted) continue;
    const key = keyOf(task);
    let score: number;
    if (fold(key) === exact) score = 0;
    else if (fold(task.title).startsWith(exact)) score = 1;
    else if (matches(`${key} ${task.title}`, q)) score = 2;
    else if (moreOf && matches(`${key} ${task.title} ${moreOf(task)}`, q)) score = 3;
    else continue;
    scored.push({ f: { task, key }, score });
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
export const CREATE_KEYS = { task: ['C'], note: ['N', 'N'], project: ['N', 'T'], habit: ['N', 'H'], interest: ['N', 'A'] } as const;

/** The global New menu: what slate creates, most common first, with its
 * shortcut on a device with a keyboard. On a touch screen the keys would read
 * as part of each label, so they are left out. */
export function newMenu(ui: Screen['ui']): MenuItem[] {
  const keys = (k: readonly string[]) => (hasPointer() ? [...k] : undefined);
  return [
    { label: 'Task', keys: keys(CREATE_KEYS.task), onselect: () => (ui.adding = '') },
    { label: 'Note', keys: keys(CREATE_KEYS.note), onselect: () => ui.newNote() },
    { label: 'Topic', keys: keys(CREATE_KEYS.project), onselect: () => ui.create('project') },
    { label: 'Habit', keys: keys(CREATE_KEYS.habit), onselect: () => ui.create('habit') },
    { label: 'Area', keys: keys(CREATE_KEYS.interest), onselect: () => ui.create('interest') },
  ];
}

/** Filters worth a command of their own: the Inbox with just these on. */
const INBOX_WITH: { id: string; label: string; filters: Filters }[] = [
  { id: 'no_area', label: 'No area', filters: { area: ['none'] } },
  { id: 'in_progress', label: 'In progress', filters: { status: ['in_progress'] } },
  { id: 'due_soon', label: 'Due soon', filters: { due: ['late', 'week'] } },
];

/** The task M and the move commands act on: the open one, else the selected row. */
export function targetTask(screen: Screen): Task | undefined {
  const tasks = screen.session.replica.tasks;
  for (const id of [screen.ui.open, screen.ui.selected]) {
    const t = id ? tasks.get(id) : undefined;
    if (t && !t.deleted) return t;
  }
  return undefined;
}

/**
 * Everything the palette can do besides opening a task, grouped as the
 * palette lists them. With a query that names no interest, one more row
 * makes it an interest.
 */
export function commands(screen: Screen, newTask: (text: string) => void, query = ''): Command[] {
  const ui = screen.ui;
  const out: Command[] = [
    { id: 'new', label: 'Create task', group: 'Create', keys: [...CREATE_KEYS.task], run: () => newTask('') },
    { id: 'new-note', label: 'Create note', group: 'Create', keys: [...CREATE_KEYS.note], run: () => ui.newNote() },
    { id: 'new-project', label: 'Create topic', group: 'Create', keys: [...CREATE_KEYS.project], run: () => ui.create('project') },
    { id: 'new-habit', label: 'Create habit', group: 'Create', keys: [...CREATE_KEYS.habit], run: () => ui.create('habit') },
    {
      id: 'new-interest',
      label: 'Create area',
      group: 'Create',
      keys: [...CREATE_KEYS.interest],
      run: () => ui.create('interest'),
    },
  ];
  out.push({ id: 'new-space', label: 'Create space', group: 'Create', run: () => (ui.newSpace = true) });
  const replica = screen.session.replica;
  const name = query.trim();
  if (name && !screen.interests.some((i) => i.name.toLowerCase() === name.toLowerCase())) {
    const make = (active: boolean) => () => {
      const made = createInterest(replica, replica.interests.values(), name, '', active);
      if (made) ui.showInterest(made.id);
    };
    out.push({
      id: 'new-interest-named',
      label: `New area “${name}”`,
      group: 'Create',
      keywords: query,
      hint: 'Starts active',
      run: make(true),
      actions: [{ modifier: 'shift', label: 'Add to Someday', run: make(false) }],
    });
  }
  const task = targetTask(screen);
  if (task) {
    const key = screen.key(task);
    out.push(
      { id: 'move-project', label: `Move ${key} to topic…`, group: 'Task', keys: ['M'], run: () => (ui.moving = 'project') },
      { id: 'move-space', label: `Move ${key} to space…`, group: 'Task', run: () => (ui.moving = 'space') },
      {
        id: 'archive-task',
        label: `${task.archived_at == null ? 'Archive' : 'Unarchive'} ${key}`,
        group: 'Task',
        keys: ['E'],
        run: () => toggleArchive(screen, task),
      },
    );
  }
  const go = (c: Omit<Command, 'group'>) => out.push({ ...c, group: 'Go to' });
  go({ id: 'view-inbox', label: 'Go to Inbox', run: () => ui.showInbox() });
  for (const { id, label, filters } of INBOX_WITH)
    go({ id: `view-${id}`, label: `Go to Inbox: ${label}`, run: () => (ui.showInbox(), screen.filter(filters)) });
  screen.spaces.forEach((s, n) =>
    go({ id: `space-${s.id}`, label: `Switch to ${s.name}`, keys: [String(n + 1)], run: () => ui.showSpace(s.id) }),
  );
  go({
    id: 'space-all',
    label: 'Switch to All spaces',
    keys: [String(screen.spaces.length + 1)],
    run: () => ui.showSpace('all'),
  });
  go({ id: 'habits', label: 'Go to Habits', run: () => ui.showHabits() });
  go({ id: 'interests', label: 'Go to Areas', run: () => ui.showInterests() });
  go({ id: 'archive', label: 'Go to Archive', run: () => ui.showArchive() });
  go({ id: 'review', label: 'Go to Review', run: () => ui.showReview() });
  go({ id: 'spaces', label: 'Manage spaces', run: () => (ui.settings = 'spaces') });
  for (const i of screen.interests)
    go({
      id: `interest-${i.id}`,
      label: `Open area ${i.name}`,
      hint: STATE_NAMES[i.state],
      run: () => ui.showInterest(i.id),
    });
  const closed = new Set(screen.closedTopics);
  for (const p of new Set([...screen.projects, ...closed]))
    go({ id: `project-${p.id}`, label: `Open topic ${p.name}`, hint: closed.has(p) ? 'Closed' : undefined, run: () => ui.showProject(p.id) });
  for (const h of screen.habits) {
    if (screen.habitStats.get(h.id)?.today.done) continue;
    out.push({
      id: `tick-${h.id}`,
      label: `Tick ${h.name} for today`,
      group: 'Habits',
      run: () => tap(screen.session.replica, h, screen.day),
    });
  }
  // Timers: stop each one that runs, or all; start one on the open or
  // selected task beside the others, or switch to it.
  const picked = ui.open ?? ui.selected;
  const target = picked ? replica.tasks.get(picked) : undefined;
  const timed = screen.timers
    .map((e) => (e.task_id ? replica.tasks.get(e.task_id) : undefined))
    .filter((t): t is Task => !!t && !t.deleted);
  for (const t of timed) {
    out.push({
      id: `timer-stop-${t.id}`,
      label: `Stop timer on ${screen.key(t)}`,
      group: 'Timer',
      keys: t.id === target?.id ? ['T'] : undefined,
      run: () => stopTask(replica, t.id, replica.clock.now()),
    });
  }
  if (timed.length > 1) {
    out.push({
      id: 'timer-stop-all',
      label: `Stop all ${timed.length} timers`,
      group: 'Timer',
      run: () => stopTimer(replica, replica.clock.now()),
    });
  }
  const targetTimed = !!target && timed.some((t) => t.id === target.id);
  if (target && !target.deleted && !targetTimed) {
    out.push({
      id: 'timer-start',
      label: `Start timer on ${screen.key(target)}`,
      group: 'Timer',
      keys: ['T'],
      run: () => toggleTimer(replica, target.id, replica.clock.now()),
    });
  }
  if (target && !target.deleted && timed.some((t) => t.id !== target.id)) {
    out.push({
      id: 'timer-switch',
      label: `Time only ${screen.key(target)}`,
      group: 'Timer',
      keys: ['⇧T'],
      run: () => toggleTimer(replica, target.id, replica.clock.now(), true),
    });
  }
  const set = (f: () => void) => () => {
    f();
    ui.save();
  };
  const view = (c: Omit<Command, 'group'>) => out.push({ ...c, group: 'View' });
  view({ id: 'list', label: 'Show as list', keys: ['L'], run: set(() => (ui.layout = 'list')) });
  view({ id: 'board', label: 'Show as board', keys: ['B'], run: set(() => (ui.layout = 'board')) });
  view({ id: 'group-status', label: 'Group by status', run: set(() => (ui.groupBy = 'status')) });
  view({ id: 'group-priority', label: 'Group by priority', run: set(() => (ui.groupBy = 'priority')) });
  view({
    id: 'key-hints',
    label: ui.keyHints ? 'Hide keyboard hints' : 'Show keyboard hints',
    keys: ['?'],
    run: () => (ui.keyHints = !ui.keyHints),
  });
  for (const s of screen.spaces)
    out.push({ id: `hours-${s.id}`, label: `Set hours for ${s.name}`, group: 'Settings', run: () => (ui.hours = s.id) });
  out.push({ id: 'settings', label: 'Open settings', group: 'Settings', run: () => (ui.settings = 'spaces') });
  return out;
}
