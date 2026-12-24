// What a task is called in messages, menus and labels: its title. Its id is
// kept to the open card's menu, search and Copy ID.

import type { Task } from './types';

/** How much of a title fits in a message. */
const SHORT = 60;

export function titleOf(t: Pick<Task, 'title'>): string {
  return t.title || 'Untitled';
}

/** “Fix the tap”, cut when it's long, to name a task inside a sentence. */
export function quoted(t: Pick<Task, 'title'>): string {
  const title = titleOf(t);
  return `“${title.length > SHORT ? `${title.slice(0, SHORT - 1).trimEnd()}…` : title}”`;
}

/** A parent line without the parent's id: what a screen reader says. */
export const PARENT_WORDS = { name: (_: string, title: string) => `Subtask of ${title}` };

/** A line that says it all in its title, like "Blocked by Buy new hinges". */
export const PLAIN_WORDS = { name: (_: string, title: string) => title };
