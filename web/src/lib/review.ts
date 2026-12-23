// A review of a period on the device: tasks done in it, grouped by
// space and then topic, with the time tracked in it, how many tasks
// were canceled and which topics finished. Archived work counts like any
// other; archive only hides. Days run 4 AM to 4 AM, as on the server.

import { taskSpaces, topicSpaces } from './space-items';
import { closedAt } from './archive';
import { addDays, habitDay, dayStartMs } from './habits';
import { sortedSpaces } from './spaces';
import type { Replica } from './replica.svelte';
import { isNote, type Space, type Topic, type Task } from './types';
import { isoDate } from './view';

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

export interface TopicReview {
  /** null for work with no topic. */
  topic: Topic | null;
  done: Task[];
  canceled: number;
  timeMs: number;
  /** When the topic finished in the period, or null. */
  finishedAt: number | null;
}

export interface SpaceReview {
  /** null for work with no space. */
  space: Space | null;
  done: number;
  timeMs: number;
  topics: TopicReview[];
}

export interface Review {
  done: number;
  canceled: number;
  topicsFinished: number;
  timeMs: number;
  spaces: SpaceReview[];
}

/** The review of the days `from` to `to`, both included. */
export function review(r: Replica, from: string, to: string, now: number): Review {
  const start = dayStartMs(from);
  const end = dayStartMs(addDays(to, 1));
  const liveTopic = (id: string | null) => {
    const p = id ? r.topics.get(id) : undefined;
    return p && !p.deleted ? p : null;
  };
  const homeOf = (t: Task): [string | null, string | null] => {
    const p = liveTopic(t.topic_id);
    return [taskSpaces(t, r)[0]?.id ?? null, p ? p.id : null];
  };

  const groups = new Map<string, TopicReview & { space: string | null }>();
  const group = (space: string | null, topic: string | null) => {
    const key = `${space ?? ''}|${topic ?? ''}`;
    let g = groups.get(key);
    if (!g) {
      g = { space, topic: liveTopic(topic), done: [], canceled: 0, timeMs: 0, finishedAt: null };
      groups.set(key, g);
    }
    return g;
  };

  for (const t of r.tasks.values()) {
    if (t.deleted || isNote(t)) continue;
    const at = closedAt(t);
    if (at == null || at < start || at >= end) continue;
    const g = group(...homeOf(t));
    if (t.status === 'canceled') g.canceled++;
    else g.done.push(t);
  }
  for (const e of r.timeentries.values()) {
    if (e.deleted || e.started_at == null || !e.task_id) continue;
    const t = r.tasks.get(e.task_id);
    if (!t || t.deleted) continue;
    const ms = Math.min(e.ended_at ?? now, end) - Math.max(e.started_at, start);
    if (ms > 0) group(...homeOf(t)).timeMs += ms;
  }
  for (const p of r.topics.values()) {
    if (p.deleted || p.status !== 'done') continue;
    const at = closedAt(p);
    if (at == null || at < start || at >= end) continue;
    group(topicSpaces(p, r)[0]?.id ?? null, p.id).finishedAt = at;
  }

  const bySpace = new Map<string | null, TopicReview[]>();
  let done = 0;
  let canceled = 0;
  let timeMs = 0;
  let topicsFinished = 0;
  for (const g of groups.values()) {
    if (!g.done.length && !g.canceled && !g.timeMs && g.finishedAt == null) continue;
    g.done.sort((a, b) => (closedAt(a) ?? 0) - (closedAt(b) ?? 0));
    done += g.done.length;
    canceled += g.canceled;
    timeMs += g.timeMs;
    if (g.finishedAt != null) topicsFinished++;
    const { space, ...rest } = g;
    bySpace.set(space, [...(bySpace.get(space) ?? []), rest]);
  }

  const weight = (p: TopicReview) => p.done.length * 3_600_000 + p.timeMs;
  const order = [...sortedSpaces(r.spaces.values()).map((i) => i.id), null];
  const spaces: SpaceReview[] = [];
  for (const id of [...bySpace.keys()].sort((a, b) => order.indexOf(a) - order.indexOf(b))) {
    const topics = bySpace.get(id)!;
    topics.sort((a, b) => Number(!a.topic) - Number(!b.topic) || weight(b) - weight(a));
    const space = id ? (r.spaces.get(id) ?? null) : null;
    spaces.push({
      space,
      done: topics.reduce((n, p) => n + p.done.length, 0),
      timeMs: topics.reduce((n, p) => n + p.timeMs, 0),
      topics,
    });
  }
  // Spaces with more in them first; work with no space last.
  spaces.sort((a, b) => Number(!a.space) - Number(!b.space) || b.done * 3_600_000 + b.timeMs - (a.done * 3_600_000 + a.timeMs));
  return { done, canceled, topicsFinished, timeMs, spaces };
}

/** Slate's day now: before 4 AM it's still yesterday. */
export const reviewToday = (now = new Date()) => habitDay(now);
