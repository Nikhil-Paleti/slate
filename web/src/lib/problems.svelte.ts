// The session's problems (a failed save or sync) as mica toasts that stay
// until dismissed. Dismissing one drops it from the session too.

import { dismiss, toast, toasts } from 'mica';
import { untrack } from 'svelte';

const idOf = (problem: string) => `problem:${problem}`;

/** Keeps a `problem` toast up for each of `source.problems`. Call while a component sets up. */
export function showProblems(source: { problems: string[] }): void {
  const up = new Set<string>();

  $effect(() => {
    const list = source.problems;
    untrack(() => {
      const live = new Set(list.map(idOf));
      for (const p of list) {
        if (up.has(idOf(p))) continue;
        up.add(idOf(p));
        toast(p, { tone: 'problem', id: idOf(p) });
      }
      for (const id of [...up]) {
        if (live.has(id)) continue;
        up.delete(id);
        dismiss(id);
      }
    });
  });

  $effect(() => {
    const shown = new Set(toasts.map((t) => t.id));
    untrack(() => {
      const gone = [...up].filter((id) => !shown.has(id));
      if (!gone.length) return;
      for (const id of gone) up.delete(id);
      source.problems = source.problems.filter((p) => !gone.includes(idOf(p)));
    });
  });
}
