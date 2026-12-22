// A review of a period on the device: tasks done in it, grouped by
// interest and then project, with the time tracked in it, how many tasks
// were canceled and which projects finished. Archived work counts like any
// other; archive only hides. Days run 4 AM to 4 AM, as on the server.

import { taskAreas, topicAreas } from './areas';
import { closedAt } from './archive';
import { addDays, habitDay } from './habits';
import { sortedInterests } from './interests';
import type { Replica } from './replica.svelte';
import { isNote, type Interest, type Project, type Task } from './types';
import { isoDate, type SpaceChoice } from './view';
import { dayStartMs } from './week';

/** The periods the page offers, and a custom one. */
export type Period = 'year' | 'last_year' | 'months_6' | 'months_12' | 'custom';

/** First and last day of a period, YYYY-MM-DD, `today` being slate's day now. */
export function periodDays(period: Exclude<Period, 'custom'>, today: string): [string, string] {
  const y = +today.slice(0, 4);
  if (period === 'year') return [`${y}-01-01`, today];
  if (period === 'last_year') return [`${y - 1}-01-01`, `${y - 1}-12-31`];
  const months = period === 'months_6' ? 6 : 12;
  const d = new Date(y, +today.slice(5, 7) - 1 - months, +today.slice(8, 10));
  return [addDays(isoDate(d), 1), today];
}

export interface ProjectReview {
  /** null for work with no project. */
  project: Project | null;
  done: Task[];
  canceled: number;
  timeMs: number;
  /** When the project finished in the period, or null. */
  finishedAt: number | null;
}

export interface InterestReview {
  /** null for work with no interest. */
  interest: Interest | null;
  done: number;
  timeMs: number;
  projects: ProjectReview[];
}

export interface Review {
  done: number;
  canceled: number;
  projectsFinished: number;
  timeMs: number;
  interests: InterestReview[];
}

/** The review of the days `from` to `to`, both included. */
export function review(r: Replica, from: string, to: string, now: number, space: SpaceChoice = 'all'): Review {
  const start = dayStartMs(from);
  const end = dayStartMs(addDays(to, 1));
  const gone = new Set([...r.spaces.values()].filter((s) => s.deleted).map((s) => s.id));
  const inSpace = (s: string | null) => !!s && !gone.has(s) && (space === 'all' || space === s);
  const liveProject = (id: string | null) => {
    const p = id ? r.projects.get(id) : undefined;
    return p && !p.deleted ? p : null;
  };
  const homeOf = (t: Task): [string | null, string | null] => {
    const p = liveProject(t.project_id);
    return [taskAreas(t, r)[0]?.id ?? null, p ? p.id : null];
  };

  const groups = new Map<string, ProjectReview & { interest: string | null }>();
  const group = (interest: string | null, project: string | null) => {
    const key = `${interest ?? ''}|${project ?? ''}`;
    let g = groups.get(key);
    if (!g) {
      g = { interest, project: liveProject(project), done: [], canceled: 0, timeMs: 0, finishedAt: null };
      groups.set(key, g);
    }
    return g;
  };

  for (const t of r.tasks.values()) {
    if (t.deleted || isNote(t) || !inSpace(t.space_id)) continue;
    const at = closedAt(t);
    if (at == null || at < start || at >= end) continue;
    const g = group(...homeOf(t));
    if (t.status === 'canceled') g.canceled++;
    else g.done.push(t);
  }
  for (const e of r.timeentries.values()) {
    if (e.deleted || e.started_at == null || !e.task_id) continue;
    const t = r.tasks.get(e.task_id);
    if (!t || t.deleted || !inSpace(t.space_id)) continue;
    const ms = Math.min(e.ended_at ?? now, end) - Math.max(e.started_at, start);
    if (ms > 0) group(...homeOf(t)).timeMs += ms;
  }
  for (const p of r.projects.values()) {
    if (p.deleted || p.status !== 'done' || !inSpace(p.space_id)) continue;
    const at = closedAt(p);
    if (at == null || at < start || at >= end) continue;
    group(topicAreas(p, r)[0]?.id ?? null, p.id).finishedAt = at;
  }

  const byInterest = new Map<string | null, ProjectReview[]>();
  let done = 0;
  let canceled = 0;
  let timeMs = 0;
  let projectsFinished = 0;
  for (const g of groups.values()) {
    if (!g.done.length && !g.canceled && !g.timeMs && g.finishedAt == null) continue;
    g.done.sort((a, b) => (closedAt(a) ?? 0) - (closedAt(b) ?? 0));
    done += g.done.length;
    canceled += g.canceled;
    timeMs += g.timeMs;
    if (g.finishedAt != null) projectsFinished++;
    const { interest, ...rest } = g;
    byInterest.set(interest, [...(byInterest.get(interest) ?? []), rest]);
  }

  const weight = (p: ProjectReview) => p.done.length * 3_600_000 + p.timeMs;
  const order = [...sortedInterests(r.interests.values()).map((i) => i.id), null];
  const interests: InterestReview[] = [];
  for (const id of [...byInterest.keys()].sort((a, b) => order.indexOf(a) - order.indexOf(b))) {
    const projects = byInterest.get(id)!;
    projects.sort((a, b) => Number(!a.project) - Number(!b.project) || weight(b) - weight(a));
    const interest = id ? (r.interests.get(id) ?? null) : null;
    interests.push({
      interest,
      done: projects.reduce((n, p) => n + p.done.length, 0),
      timeMs: projects.reduce((n, p) => n + p.timeMs, 0),
      projects,
    });
  }
  // Interests with more in them first; work with no interest last.
  interests.sort((a, b) => Number(!a.interest) - Number(!b.interest) || b.done * 3_600_000 + b.timeMs - (a.done * 3_600_000 + a.timeMs));
  return { done, canceled, projectsFinished, timeMs, interests };
}

/** Slate's day now: before 4 AM it's still yesterday. */
export const reviewToday = (now = new Date()) => habitDay(now);
