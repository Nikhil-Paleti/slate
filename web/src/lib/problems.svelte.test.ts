// @vitest-environment happy-dom
import { dismiss, toasts } from 'mica';
import { flushSync } from 'svelte';
import { describe, expect, it } from 'vitest';
import { showProblems, showReload } from './problems.svelte';

describe('showProblems', () => {
  it('shows each problem as a toast that stays, and dismissing it drops the problem', () => {
    const source = $state({ problems: ["Couldn't sync"] });
    const stop = $effect.root(() => showProblems(source));
    flushSync();
    expect(toasts.map((t) => [t.text, t.tone, t.duration])).toEqual([["Couldn't sync", 'problem', 0]]);

    source.problems = [...source.problems, "Couldn't save"];
    flushSync();
    expect(toasts.map((t) => t.text)).toEqual(["Couldn't sync", "Couldn't save"]);

    dismiss(toasts[0]!.id);
    flushSync();
    expect(source.problems).toEqual(["Couldn't save"]);

    source.problems = [];
    flushSync();
    expect(toasts).toEqual([]);
    stop();
  });

  it('shows why a tab needs reloading, with a Reload button', () => {
    const source = $state<{ reload: string | null }>({ reload: null });
    let reloads = 0;
    const stop = $effect.root(() => showReload(source, () => reloads++));
    flushSync();
    expect(toasts).toEqual([]);
    source.reload = 'Reload to keep going.';
    flushSync();
    expect(toasts.map((t) => [t.text, t.tone, t.action?.label])).toEqual([['Reload to keep going.', 'problem', 'Reload']]);
    toasts[0]!.action!.run();
    expect(reloads).toBe(1);
    // Closed, it stays closed while the reason is the same; a new reason shows again.
    dismiss(toasts[0]!.id);
    flushSync();
    expect(toasts).toEqual([]);
    source.reload = 'A newer slate is open.';
    flushSync();
    expect(toasts.map((t) => t.text)).toEqual(['A newer slate is open.']);
    source.reload = null;
    flushSync();
    expect(toasts).toEqual([]);
    stop();
  });
});
