// What's in a task's way, and how much of what it's related to is done, with
// the words for both. How tasks are connected is in lib/links.ts.

import type { TaskLink } from './links';
import { titleOf } from './names';
import { isNote, type Task } from './types';
import { isClosed, type Progress } from './view';

/** The open tasks in its way. One that's finished or archived isn't any more, and a note never is. */
export function blockersOf(links: readonly TaskLink[]): Task[] {
  const inTheWay = links.filter((l) => l.role === 'blocked_by').map((l) => l.other);
  return inTheWay.filter((t) => !isNote(t) && !isClosed(t) && t.archived_at == null);
}

/** "Blocked by Buy new hinges", "Blocked by Buy new hinges and 1 more", or null with nothing in the way. */
export function blockedText(blockers: readonly Task[]): string | null {
  const [first, ...rest] = blockers;
  return first ? `Blocked by ${titleOf(first)}${rest.length ? ` and ${rest.length} more` : ''}` : null;
}

/** Related tasks done of all, canceled ones and notes left out. */
export function relatedProgress(links: readonly TaskLink[]): Progress | null {
  const work = links.filter((l) => l.role === 'relates' && !isNote(l.other) && l.other.status !== 'canceled');
  return work.length ? { done: work.filter((l) => l.other.status === 'done').length, total: work.length } : null;
}

/** For a row or a card: only from two related tasks up, since one says next to nothing. */
export function relatedCount(links: readonly TaskLink[]): Progress | null {
  const progress = relatedProgress(links);
  return progress && progress.total > 1 ? progress : null;
}

/** "Related to 8 tasks, 3 done", and "and 2 notes" when there are some. */
export function relatedText(links: readonly TaskLink[]): string {
  const p = relatedProgress(links);
  const related = links.filter((l) => l.role === 'relates');
  const notes = related.filter((l) => isNote(l.other)).length;
  const many = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;
  if (!p) return `Related to ${notes ? many(notes, 'note') : many(related.length, 'canceled task')}`;
  const done = !p.done ? '' : p.done < p.total ? `, ${p.done} done` : p.total > 1 ? ', all done' : ', done';
  return `Related to ${many(p.total, 'task')}${done}${notes ? `${done && ','} and ${many(notes, 'note')}` : ''}`;
}

/** "Blocked by 2, blocks 1": the open work in its way, and what waits for it. Null with neither. */
export function waitingText(links: readonly TaskLink[]): string | null {
  const by = blockersOf(links).length;
  const on = links.filter((l) => l.role === 'blocks' && !isClosed(l.other) && l.other.archived_at == null).length;
  return [by ? `Blocked by ${by}` : '', on ? `${by ? 'blocks' : 'Blocks'} ${on}` : ''].filter(Boolean).join(', ') || null;
}
