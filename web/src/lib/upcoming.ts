// Everything dated from today on, a group per day: a task shows on the day
// it's planned for, or on its due day when it has no plan day. There's no
// window: every dated day ahead shows, and days with nothing are left out.

import { byTime } from './today';
import type { Task } from './types';
import { isClosed, today } from './view';

export interface Day {
  /** YYYY-MM-DD. */
  date: string;
  /** "Today", "Tomorrow", or like "Wednesday, December 23". */
  name: string;
  tasks: Task[];
}

/** The day a task sits on: its plan day, else its due day. */
export function dayOf(i: Task): string | null {
  return i.do_on ?? i.due;
}

export function upcoming(tasks: Iterable<Task>, now = new Date()): Day[] {
  const t = today(now);
  const tomorrow = new Date(now);
  tomorrow.setDate(tomorrow.getDate() + 1);
  const tm = today(tomorrow);
  const days = new Map<string, Task[]>();
  for (const i of tasks) {
    const d = dayOf(i);
    if (i.deleted || isClosed(i) || d === null || d < t) continue;
    days.set(d, [...(days.get(d) ?? []), i]);
  }
  return [...days.keys()].sort().map((date) => ({
    date,
    name:
      date === t
        ? 'Today'
        : date === tm
          ? 'Tomorrow'
          : new Date(`${date}T12:00:00`).toLocaleDateString('en-US', { weekday: 'long', month: 'long', day: 'numeric' }),
    tasks: days.get(date)!.sort(byTime),
  }));
}
