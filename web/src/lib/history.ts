// Finding past work on the device: tasks, notes and projects by words in
// their text, archived ones too, with filters. It reads the device's own
// copy, so it works offline. Every word must appear somewhere, as in ⌘K.

import { closedAt, projectArchived, taskArchived } from './archive';
import { matches, taskText } from './palette';
import type { Replica } from './replica.svelte';
import { isNote, type Project, type Task } from './types';
import type { SpaceChoice } from './view';

/** What kind of thing a result is. */
export type HitKind = 'task' | 'note' | 'project';

/** Which work a search covers: archived only, everything, or live only. */
export type Showing = 'archived' | 'all' | 'live';

export interface HistoryQuery {
  text: string;
  space: SpaceChoice;
  kind: HitKind | null;
  project: string | null;
  interest: string | null;
  showing: Showing;
  /** First and last day, YYYY-MM-DD, on when work closed, or was made if open. */
  from: string | null;
  to: string | null;
}

export interface Hit {
  kind: HitKind;
  task?: Task;
  project?: Project;
  title: string;
  archived: boolean;
  /** Where the words were found beyond the title, a line of it, or null. */
  snippet: string | null;
  /** When it closed, or was made if open: what the date filters read. */
  at: number;
}

/** Most results a search shows. */
export const HISTORY_LIMIT = 200;

/** Midnight-free day bounds: from 4 AM on `from` to 4 AM after `to`, local time, as slate's days run. */
function dayBounds(from: string | null, to: string | null): [number, number] {
  const at = (day: string, add = 0) => {
    const [y, m, d] = day.split('-').map(Number);
    return new Date(y!, m! - 1, d! + add, 4).getTime();
  };
  return [from ? at(from) : -Infinity, to ? at(to, 1) : Infinity];
}

/** The line of `text` around its first match of a word of `query`. */
export function snippetOf(text: string, query: string): string | null {
  const low = text.toLowerCase();
  let first = -1;
  for (const w of query.toLowerCase().split(/\s+/).filter(Boolean)) {
    const i = low.indexOf(w);
    if (i >= 0 && (first < 0 || i < first)) first = i;
  }
  if (first < 0) return null;
  const start = low.lastIndexOf('\n', first) + 1;
  const end = low.indexOf('\n', first);
  let line = text.slice(start, end < 0 ? undefined : end).trim();
  if (line.length > 140) {
    const at = Math.max(0, first - start - 50);
    line = `${at > 0 ? '…' : ''}${line.slice(at, at + 130).trim()}…`;
  }
  return line;
}

/** Searches the device's copy. With no words, lists what the filters keep, newest first. */
export function searchHistory(r: Replica, q: HistoryQuery, limit = HISTORY_LIMIT): Hit[] {
  const text = q.text.trim();
  const [from, to] = dayBounds(q.from, q.to);
  const gone = new Set([...r.spaces.values()].filter((s) => s.deleted).map((s) => s.id));
  const inSpace = (s: string | null) => !!s && !gone.has(s) && (q.space === 'all' || q.space === s);
  const keep = (archived: boolean) => (q.showing === 'all' ? true : q.showing === 'archived' ? archived : !archived);
  const inRange = (at: number) => at >= from && at < to;
  const more = text ? taskText(r.tasks.values(), r.checkitems.values(), r.timeentries.values()) : new Map<string, string>();
  const hits: Hit[] = [];

  if (q.kind === null || q.kind === 'project') {
    for (const p of r.projects.values()) {
      if (p.deleted || !inSpace(p.space_id)) continue;
      if (q.project && p.id !== q.project) continue;
      if (q.interest && p.interest_id !== q.interest) continue;
      const archived = projectArchived(p, r);
      const at = closedAt(p) ?? p.created;
      if (!keep(archived) || !inRange(at)) continue;
      if (text && !matches(`${p.name} ${p.description}`, text)) continue;
      const snippet = text && !matches(p.name, text) ? snippetOf(p.description, text) : null;
      hits.push({ kind: 'project', project: p, title: p.name, archived, snippet, at });
    }
  }
  if (q.kind !== 'project') {
    for (const t of r.tasks.values()) {
      if (t.deleted || !inSpace(t.space_id)) continue;
      const kind: HitKind = isNote(t) ? 'note' : 'task';
      if (q.kind && q.kind !== kind) continue;
      if (q.project && t.project_id !== q.project) continue;
      if (q.interest) {
        const p = t.project_id ? r.projects.get(t.project_id) : undefined;
        const interest = p && !p.deleted ? p.interest_id : t.interest_id;
        if (interest !== q.interest) continue;
      }
      const archived = taskArchived(t, r);
      const at = closedAt(t) ?? t.created;
      if (!keep(archived) || !inRange(at)) continue;
      const rest = more.get(t.id) ?? '';
      if (text && !matches(`${t.title} ${rest}`, text)) continue;
      const snippet = text && !matches(t.title, text) ? snippetOf(rest, text) : null;
      hits.push({ kind, task: t, title: t.title || 'Untitled', archived, snippet, at });
    }
  }
  hits.sort((a, b) => Number(a.archived) - Number(b.archived) || b.at - a.at);
  return hits.slice(0, limit);
}

/** Where the words of `query` appear in `text`, as [start, end) ranges for Highlight. */
export function wordRanges(text: string, query: string): [number, number][] {
  const low = text.toLowerCase();
  const ranges: [number, number][] = [];
  for (const w of query.toLowerCase().split(/\s+/).filter(Boolean)) {
    for (let i = low.indexOf(w); i >= 0; i = low.indexOf(w, i + w.length)) ranges.push([i, i + w.length]);
  }
  ranges.sort((a, b) => a[0] - b[0]);
  const merged: [number, number][] = [];
  for (const r of ranges) {
    const last = merged.at(-1);
    if (last && r[0] <= last[1]) last[1] = Math.max(last[1], r[1]);
    else merged.push([r[0], r[1]]);
  }
  return merged;
}
