// What the iPhone's Today screen shows: what's late, what's due today,
// what's under way, and the few urgent or high things that come next.
// Each issue shows once, in the first section that holds it.

import type { Issue } from './types';
import { compareIssues, daysBetween, isClosed, today } from './view';

export interface Section {
  key: 'overdue' | 'today' | 'progress' | 'next';
  name: string;
  issues: Issue[];
}

/** How many urgent or high issues "Up next" shows. */
export const UP_NEXT = 5;

export function todaySections(issues: Iterable<Issue>, now = new Date()): Section[] {
  const t = today(now);
  const open = [...issues].filter((i) => !i.deleted && !isClosed(i)).sort(compareIssues);
  const taken = new Set<string>();
  const take = (key: Section['key'], name: string, test: (i: Issue) => boolean, limit = Infinity): Section => {
    const picked = open.filter((i) => !taken.has(i.id) && test(i)).slice(0, limit);
    for (const i of picked) taken.add(i.id);
    return { key, name, issues: picked };
  };
  return [
    take('overdue', 'Overdue', (i) => i.due !== null && daysBetween(t, i.due) < 0),
    take('today', 'Due today', (i) => i.due === t),
    take('progress', 'In progress', (i) => i.status === 'in_progress'),
    take('next', 'Up next', (i) => i.priority === 1 || i.priority === 2, UP_NEXT),
  ].filter((s) => s.issues.length);
}

/** "Sunday, December 6". */
export function longDate(now: Date): string {
  return now.toLocaleDateString('en-US', { weekday: 'long', month: 'long', day: 'numeric' });
}
