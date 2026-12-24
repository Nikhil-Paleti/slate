// How a task repeats: every week on set weekdays, every month on a day, or
// every year on a date. The server and the slate command work the dates out
// the same way (core/src/repeat.rs), and core/fixtures/parsers.json tests both.

import { addDays, weekday } from './habits';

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
