// The session's problems (a failed save or sync) as mica toasts that stay
// until dismissed. Dismissing one drops it from the session too. A tab
// that can't go on gets a toast with Reload instead.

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

/**
 * Keeps a toast with a Reload button up while `source.reload` says the tab
 * can't go on without one. Call while a component sets up.
 */
export function showReload(source: { reload: string | null }, reload: () => void = () => location.reload()): void {
  // Closing it doesn't make the tab work again, so it comes back while the reason holds.
  $effect(() => {
    const why = source.reload;
    const shown = toasts.find((t) => t.id === RELOAD)?.text;
    untrack(() => {
      if (why && shown !== why) toast(why, { tone: 'problem', id: RELOAD, duration: 0, action: { label: 'Reload', run: reload } });
      else if (!why && shown !== undefined) dismiss(RELOAD);
    });
  });
}

const RELOAD = 'reload';
