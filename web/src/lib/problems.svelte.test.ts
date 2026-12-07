// @vitest-environment happy-dom
import { dismiss, toasts } from 'mica';
import { flushSync } from 'svelte';
import { describe, expect, it } from 'vitest';
import { showProblems } from './problems.svelte';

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
});
