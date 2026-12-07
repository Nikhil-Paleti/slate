// What the ⌘K palette finds: issues across every space by key or title,
// and the commands that move around the app. Plain functions so the
// matching is easy to test.

import type { MenuItem } from 'mica';
import { tap } from './habits';
import type { Screen } from './screen.svelte';
import type { Issue } from './types';
import { VIEW_NAMES, type ViewName } from './view';

export interface Part {
  text: string;
  hit: boolean;
}

const fold = (s: string) => s.toLowerCase();

/** Splits text into runs that match each word of the query and runs that don't, for highlighting. */
export function highlight(text: string, query: string): Part[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.length) return [{ text, hit: false }];
  const hit = new Array<boolean>(text.length).fill(false);
  const low = fold(text);
  for (const w of words) {
    for (let at = low.indexOf(w); at !== -1; at = low.indexOf(w, at + w.length)) {
      hit.fill(true, at, at + w.length);
    }
  }
  const parts: Part[] = [];
  for (let k = 0; k < text.length; k++) {
    const last = parts.at(-1);
    if (last && last.hit === hit[k]) last.text += text[k];
    else parts.push({ text: text[k]!, hit: hit[k]! });
  }
  return parts;
}

/** Whether every word of the query is somewhere in the text. */
export function matches(text: string, query: string): boolean {
  const low = fold(text);
  return fold(query)
    .split(/\s+/)
    .filter(Boolean)
    .every((w) => low.includes(w));
}

export interface Found {
  issue: Issue;
  key: string;
}

/**
 * Issues whose key or title holds every word of the query: an exact key
 * first, then titles that start with it, then the rest, newest first.
 */
export function searchIssues(issues: Iterable<Issue>, keyOf: (i: Issue) => string, query: string, limit = 20): Found[] {
  const q = query.trim();
  if (!q) return [];
  const exact = fold(q);
  const scored: { f: Found; score: number }[] = [];
  for (const issue of issues) {
    if (issue.deleted) continue;
    const key = keyOf(issue);
    let score: number;
    if (fold(key) === exact) score = 0;
    else if (fold(issue.title).startsWith(exact)) score = 1;
    else if (matches(`${key} ${issue.title}`, q)) score = 2;
    else continue;
    scored.push({ f: { issue, key }, score });
  }
  scored.sort((a, b) => a.score - b.score || b.f.issue.updated - a.f.issue.updated);
  return scored.slice(0, limit).map((s) => s.f);
}

export interface Command {
  id: string;
  label: string;
  /** A shortcut to show beside it. */
  keys?: string;
  run: () => void;
}

/** The shortcut for each thing slate creates, as shown in the New menu and the palette. */
export const CREATE_KEYS = { issue: ['C'], project: ['N', 'P'], habit: ['N', 'H'] } as const;

/** The global New menu: what slate creates, most common first, with its shortcut. */
export function newMenu(ui: Screen['ui']): MenuItem[] {
  return [
    { label: 'Issue', shortcut: CREATE_KEYS.issue.join(' '), onselect: () => (ui.adding = '') },
    { label: 'Project', shortcut: CREATE_KEYS.project.join(' '), onselect: () => ui.create('project') },
    { label: 'Habit', shortcut: CREATE_KEYS.habit.join(' '), onselect: () => ui.create('habit') },
  ];
}

const VIEWS: ViewName[] = ['all', 'in_progress', 'due_soon', 'agents'];

/** Everything the palette can do besides opening an issue. */
export function commands(screen: Screen, newIssue: (text: string) => void): Command[] {
  const ui = screen.ui;
  const out: Command[] = [{ id: 'new', label: 'Create issue', keys: 'C', run: () => newIssue('') }];
  for (const v of VIEWS) out.push({ id: `view-${v}`, label: `Go to ${VIEW_NAMES[v]}`, run: () => ui.showView(v) });
  screen.spaces.forEach((s, n) =>
    out.push({ id: `space-${s.id}`, label: `Switch to ${s.name}`, keys: String(n + 1), run: () => ui.showSpace(s.id) }),
  );
  out.push({
    id: 'space-all',
    label: 'Switch to All spaces',
    keys: String(screen.spaces.length + 1),
    run: () => ui.showSpace('all'),
  });
  out.push({ id: 'projects', label: 'Go to Projects', run: () => ui.showProjects() });
  out.push({ id: 'habits', label: 'Go to Habits', run: () => ui.showHabits() });
  for (const h of screen.habits) {
    if (screen.habitStats.get(h.id)?.today.done) continue;
    out.push({ id: `tick-${h.id}`, label: `Tick ${h.name} for today`, run: () => tap(screen.session.replica, h, screen.day) });
  }
  for (const p of screen.projects) out.push({ id: `project-${p.id}`, label: `Open project ${p.name}`, run: () => ui.showProject(p.id) });
  const set = (f: () => void) => () => {
    f();
    ui.save();
  };
  out.push(
    { id: 'list', label: 'Show as list', keys: 'L', run: set(() => (ui.layout = 'list')) },
    { id: 'board', label: 'Show as board', keys: 'B', run: set(() => (ui.layout = 'board')) },
    { id: 'group-status', label: 'Group by status', run: set(() => (ui.groupBy = 'status')) },
    { id: 'group-priority', label: 'Group by priority', run: set(() => (ui.groupBy = 'priority')) },
    { id: 'settings', label: 'Open settings', run: () => (ui.settings = true) },
  );
  return out;
}
