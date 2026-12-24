// How a task repeats: every week on set weekdays, every month on a day, or
// every year on a date. The server and the slate command work the dates out
// the same way (core/src/repeat.rs), and core/fixtures/parsers.json tests both.

import { itemsOf } from './checklist';
import { addDays, weekday } from './habits';
import { planSpan, startOn } from './plan';
import { sameValue, type Replica } from './replica.svelte';
import type { Task } from './types';
import { daysBetween, isClosed } from './view';

/** Weekdays run from Monday = 1 to Sunday = 7. A day a month doesn't have is its last day. */
export type Repeats = { every: 'week'; days: number[] } | { every: 'month'; day: number } | { every: 'year'; month: number; day: number };

const DAYS = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];

const pad = (n: number) => String(n).padStart(2, '0');

/** This day of that month, or the month's last when it has no such day. `month` counts from 1, and 13 is the next January. */
function dayIn(year: number, month: number, day: number): string {
  const first = new Date(Date.UTC(year, month - 1, 1));
  const [y, m] = [first.getUTCFullYear(), first.getUTCMonth() + 1];
  return `${y}-${pad(m)}-${pad(Math.min(day, new Date(Date.UTC(y, m, 0)).getUTCDate()))}`;
}

/** The rule's first date after `after`. Both YYYY-MM-DD. */
export function nextDate(rule: Repeats, after: string): string {
  if (rule.every === 'week') {
    let d = addDays(after, 1);
    while (!rule.days.includes(weekday(d))) d = addDays(d, 1);
    return d;
  }
  const [y, m] = [+after.slice(0, 4), +after.slice(5, 7)];
  const at = (n: number) => (rule.every === 'month' ? dayIn(y, m + n, rule.day) : dayIn(y + n, rule.month, rule.day));
  return at(0) > after ? at(0) : at(1);
}

/** The rule's first date on `day` or after it. */
export function dateFrom(rule: Repeats, day: string): string {
  return nextDate(rule, addDays(day, -1));
}

/** The rule that fits a day: its weekday, its day of the month, or its date. */
export function ruleOn(every: Repeats['every'], day: string): Repeats {
  if (every === 'week') return { every, days: [weekday(day)] };
  if (every === 'month') return { every, day: +day.slice(8, 10) };
  return { every, month: +day.slice(5, 7), day: +day.slice(8, 10) };
}

/** "Every Tuesday", "Every Mon, Wed and Fri", "Every month on the 1st", "Every year on Apr 15". */
export function repeatText(rule: Repeats): string {
  if (rule.every === 'month') return `Every month on the ${nth(rule.day)}`;
  if (rule.every === 'year') return `Every year on ${new Date(2024, rule.month - 1, rule.day).toLocaleDateString('en-US', { month: 'short', day: 'numeric' })}`;
  const { days } = rule;
  if (days.length === 7) return 'Every day';
  if (days.join() === '1,2,3,4,5') return 'Every weekday';
  if (days.length === 1) return `Every ${DAYS[days[0]! - 1]}`;
  const names = days.map((d) => DAYS[d - 1]!.slice(0, 3));
  return `Every ${names.slice(0, -1).join(', ')} and ${names.at(-1)}`;
}

function nth(n: number): string {
  const teen = n > 10 && n < 14;
  return `${n}${(!teen && ['th', 'st', 'nd', 'rd'][n % 10]) || 'th'}`;
}

/** Whether a task will come back: open, with a rule. Lists show only this turn. */
export function isRepeating(t: Task): t is Task & { repeats: Repeats } {
  return t.repeats !== null && t.status !== null && !isClosed(t);
}

/** The date after this turn: past the date it stands for and all of its days, so moving its day doesn't move the rest. */
export function nextTurn(t: Task): string | null {
  if (!t.repeats) return null;
  const days = [t.repeat_day ?? t.do_on, planSpan(t)?.to].filter((d) => typeof d === 'string').sort();
  return days.length ? nextDate(t.repeats, days.at(-1)!) : null;
}

/** "Tue, Dec 29", with the year when it's half a year off or more. */
export function turnText(day: string, today: string): string {
  const far = daysBetween(today, day) >= 180;
  return new Date(`${day}T12:00:00`).toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric', year: far ? 'numeric' : undefined });
}

/** "Missed Dec 22", on the turn that took a missed one's place. */
export function missedText(t: Task): string | null {
  if (!isRepeating(t) || !t.missed_on) return null;
  return `Missed ${new Date(`${t.missed_on}T12:00:00`).toLocaleDateString('en-US', { month: 'short', day: 'numeric' })}`;
}

/**
 * Sets how a task repeats, or that it doesn't. Its day stays when it's one of
 * the rule's dates, and else moves to the first after it, or after `today` for
 * a day that has passed; the server does the same (src/repeats.rs).
 */
export function setRepeats(r: Replica, t: Task, rule: Repeats | null, today: string): void {
  if (sameValue(rule, t.repeats)) return;
  if (!rule) return r.edit('task', t.id, { repeats: null, repeat_day: null, missed_on: null });
  const on = t.do_on ?? today;
  const day = dateFrom(rule, on) === on ? on : dateFrom(rule, on > today ? on : today);
  r.edit('task', t.id, { ...(day === t.do_on ? {} : startOn(t, day)), repeats: rule, repeat_day: day, missed_on: null });
}

/** Leaves this turn out: the same task moves on to the next date, its checklist unticked. Returns an undo, or null for one that doesn't repeat. */
export function skipTurn(r: Replica, t: Task): (() => void) | null {
  const day = nextTurn(t);
  if (!day) return null;
  return r.withUndo(() => {
    for (const k of itemsOf(r.checkitems.values(), t.id)) if (k.done) r.edit('checkitem', k.id, { done: false });
    const from = t.repeat_day ?? t.do_on;
    const due = t.due && from ? { due: addDays(day, daysBetween(from, t.due)) } : {};
    r.edit('task', t.id, { ...startOn(t, day), ...due, repeat_day: day, missed_on: null, ...(t.status === 'in_progress' ? { status: 'todo' as const } : {}) });
  });
}
