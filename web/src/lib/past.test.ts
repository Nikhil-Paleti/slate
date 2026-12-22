// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Levels } from './past';
import { fakePast } from './test/fake-past';

afterEach(() => {
  vi.useRealTimers();
  history.replaceState(null, '', '/');
});

describe('the browser history of open tasks', () => {
  it('adds an entry for each task opened and takes it away when it closes', () => {
    const past = fakePast();
    const levels = new Levels(past);
    levels.sync(1, '/t/PER-1');
    levels.sync(2, '/t/PER-2');
    expect(past.entries.map((e) => e.path)).toEqual(['/', '/t/PER-1', '/t/PER-2']);
    levels.sync(1, '/t/PER-1');
    expect([past.at, location.pathname]).toEqual([1, '/t/PER-1']);
  });

  it('swaps the address in place for another task as deep', () => {
    const past = fakePast();
    const levels = new Levels(past);
    levels.sync(1, '/t/PER-1');
    levels.sync(1, '/t/PER-2');
    expect(past.entries.map((e) => e.path)).toEqual(['/', '/t/PER-2']);
  });

  it('tells his own Back from the app closing a task', () => {
    const past = fakePast();
    const levels = new Levels(past);
    levels.sync(1, '/t/PER-1');
    past.go(-1);
    expect(levels.popped(1)).toBe(1);
    past.go(1);
    expect(levels.popped(0)).toBe(-1);
    levels.sync(0, '/');
    expect(levels.popped(0)).toBe(0);
  });

  it('carries on when there is nothing to go back to', () => {
    vi.useFakeTimers();
    const past = fakePast();
    past.replaceState({ slate: 1 }, '', '/t/PER-1');
    const levels = new Levels(past);
    levels.sync(0, '/');
    expect(location.pathname).toBe('/t/PER-1');
    vi.advanceTimersByTime(600);
    expect(location.pathname).toBe('/');
    levels.sync(1, '/t/PER-2');
    expect(location.pathname).toBe('/t/PER-2');
  });
});
