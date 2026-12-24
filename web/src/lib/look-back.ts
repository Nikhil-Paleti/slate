// Review: the periods it offers, what the server answers for one, and the
// words the page puts around the numbers. The numbers are worked out on the
// server alone (src/review), for the app, the `slate` command and agents.

import { addDays, weekday } from './habits';
import type { WeekDay } from './settings';
import { daysBetween } from './view';

/** A task as a review names it. */
export interface Reviewed {
  id: string;
  title: string;
  /** When it was closed, Unix ms, or null while open. */
  closed_at: number | null;
}

export interface TopicWork {
  /** Null for work in no topic. */
  topic: { id: string; name: string; finished_at: number | null } | null;
  done: (Reviewed & { time_ms: number; agent?: string })[];
  /** Had time in the period, and isn't done. */
  worked_on: (Reviewed & { time_ms: number })[];
  canceled: number;
  time_ms: number;
}

export interface SpaceWork {
  /** Null for work in no space. */
  space: { id: string; name: string } | null;
  done: number;
  time_ms: number;
  topics: TopicWork[];
}

export type Kind = 'created' | 'updated' | 'finished';
export type Who = 'both' | 'you' | 'agents';

export interface HourRow {
  /** The row's day, YYYY-MM-DD, or its day of the week (0 is Sunday). */
  day?: string;
  weekday?: number;
  days: number;
  done: number;
  time_ms: number;
  /** 24 counts from `first_hour` on. */
  you: Record<Kind, number[]>;
  agents: Record<Kind, number[]>;
}

/** The count in one hour of a row, for his changes, his agents' or both. */
export function inHour(row: HourRow, who: Who, kind: Kind, hour: number): number {
  if (who === 'both') return (row.you[kind][hour] ?? 0) + (row.agents[kind][hour] ?? 0);
  return row[who][kind][hour] ?? 0;
}

export interface Busiest {
  changes: number;
  /** The busiest row, or null when two tie. */
  row: number | null;
  /** The busiest hours, on a 24-hour clock. */
  from: number;
  to: number;
  /** Their part of all changes, in percent. */
  share: number;
}

export interface Plans {
  /** The first day that counts. */
  from: string;
  planned: number;
  kept: number;
}

/** `GET /api/v2/review`; docs/internals.md says what each part means. */
export interface Review {
  from: string;
  to: string;
  done: number;
  done_by_agents: number;
  done_untimed: number;
  canceled: number;
  topics_finished: number;
  time_ms: number;
  previous: { from: string; to: string; done: number; time_ms: number; plans: Plans | null } | null;
  spaces: SpaceWork[];
  estimates: {
    tasks: number;
    /** Minutes. */
    estimate: number;
    time_ms: number;
    furthest_off: (Reviewed & { estimate: number; time_ms: number })[];
  } | null;
  plans: Plans | null;
  slipped: (Reviewed & { first_planned: string; planned: string; days_late: number; moves: number })[];
  hours: {
    by: 'day' | 'weekday';
    first_hour: number;
    rows: HourRow[];
    busiest: Record<Who, Record<Kind | 'all', Busiest | null>>;
  };
  agents: { name: string; created: number; updated: number; finished: number }[];
  changes_since: number;
}

export type Period = 'days_7' | 'week' | 'last_week' | 'month' | 'year' | 'own';

/** The days to review and the first of the ones to compare them with, each YYYY-MM-DD. */
export interface Asked {
  from: string;
  to: string;
  before: string;
  /** What they're compared with: "the 7 days before". */
  than: string;
}

const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

/** The days a period names, `today` being slate's day now; `own` gives his own first and last. */
export function asked(period: Period, today: string, weekStart: WeekDay, own: [string, string]): Asked {
  const [year, month] = [+today.slice(0, 4), +today.slice(5, 7)];
  const week = addDays(today, -((weekday(today) - weekStart + 7) % 7));
  switch (period) {
    case 'week':
      return { from: week, to: today, before: addDays(week, -7), than: 'the same days last week' };
    case 'last_week': {
      const from = addDays(week, -7);
      return { from, to: addDays(week, -1), before: addDays(from, -7), than: 'the week before' };
    }
    case 'month': {
      const last = month === 1 ? `${year - 1}-12` : `${year}-${String(month - 1).padStart(2, '0')}`;
      return { from: `${today.slice(0, 7)}-01`, to: today, before: `${last}-01`, than: `the same days in ${MONTHS[(month + 10) % 12]}` };
    }
    case 'year':
      return { from: `${year}-01-01`, to: today, before: `${year - 1}-01-01`, than: `the same days in ${year - 1}` };
    case 'own':
      return daysBefore(...own);
    default:
      return daysBefore(addDays(today, -6), today);
  }
}

function daysBefore(from: string, to: string): Asked {
  const days = daysBetween(from, to) + 1;
  return { from, to, before: addDays(from, -days), than: days === 1 ? 'the day before' : `the ${days} days before` };
}

const date = (day: string) => new Date(+day.slice(0, 4), +day.slice(5, 7) - 1, +day.slice(8, 10));

/** "Dec 16", with its year unless that's `today`'s. */
export function dayText(day: string, today: string): string {
  const year = day.slice(0, 4) === today.slice(0, 4) ? undefined : 'numeric';
  return date(day).toLocaleDateString('en-US', { month: 'short', day: 'numeric', year });
}

/** "Wed, Dec 16". */
export function fullDayText(day: string): string {
  return date(day).toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' });
}

/** "4 more than the 7 days before"; undefined when both are nothing. */
export function compared(now: number, before: number, than: string, write: (n: number) => string = String): string | undefined {
  if (!now && !before) return undefined;
  // What's written the same isn't "0m less".
  if (write(now) === write(before)) return `Same as ${than}`;
  return `${write(Math.abs(now - before))} ${now > before ? 'more' : 'less'} than ${than}`;
}

/** "32% over", "On target", "10% under". */
export function againstEstimate(estimate: number, timeMs: number): string {
  const percent = Math.round((timeMs / (estimate * 60_000) - 1) * 100);
  if (!percent) return 'On target';
  return `${Math.abs(percent)}% ${percent > 0 ? 'over' : 'under'}`;
}

/** An hour on the clock: "8 PM". */
export function hourText(hour: number): string {
  return `${hour % 12 || 12} ${hour % 24 < 12 ? 'AM' : 'PM'}`;
}

const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];

/** A day's name; `weekday` calls Sunday 7. */
const nameOf = (day: string) => WEEKDAYS[weekday(day) % 7]!;

/** A row's day in the grid: "Wed 16", or "Wed" for all of them. */
export function rowText(row: HourRow): string {
  if (row.day === undefined) return WEEKDAYS[row.weekday ?? 0]!.slice(0, 3);
  return `${nameOf(row.day).slice(0, 3)} ${+row.day.slice(8)}`;
}

/** The same in a sentence: "Wednesday", or "Wednesdays". A second Wednesday in the grid needs its date. */
export function rowName(row: HourRow, rows: HourRow[]): string {
  if (row.day === undefined) return `${WEEKDAYS[row.weekday ?? 0]}s`;
  return rows.length <= 7 ? nameOf(row.day) : fullDayText(row.day);
}

/** The sentence over the grid: when the changes counted fell most. */
export function busiestText(busy: Busiest | null, rows: HourRow[], who: Who): string {
  if (!busy) return 'Too few changes here to say when the busiest hours are.';
  const row = busy.row === null ? undefined : rows[busy.row];
  const on = row ? `on ${rowName(row, rows)}, and ` : '';
  return `${{ both: 'You and your agents were', you: 'You were', agents: 'Your agents were' }[who]} busiest ${on}between ${hourText(busy.from)} and ${hourText(busy.to)}: ${busy.share}% of ${busy.changes.toLocaleString('en-US')} changes fell in those three hours.`;
}

/** "3 tasks", "1 task". */
export function countOf(n: number, one: string, many = `${one}s`): string {
  return `${n.toLocaleString('en-US')} ${n === 1 ? one : many}`;
}

