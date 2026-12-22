// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import TimeBadge from './TimeBadge.svelte';

function draw(props: { time: { own: number; total: number } | null; running: boolean; estimate?: number | null; compact?: boolean }) {
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(TimeBadge, { target, props: { ...props, label: 'Time on WRK-1' } });
  flushSync();
  return { target, comp };
}

describe('time on a row', () => {
  it('shows the estimate on an hourglass until time is tracked', () => {
    const { target, comp } = draw({ time: null, running: false, estimate: 120 });
    expect(target.textContent?.trim()).toBe('2h');
    expect(target.querySelector('.mica-icon')).toBeTruthy();
    expect(target.querySelector('.mica-estimate-bar')).toBeNull();
    unmount(comp);
  });

  it('shows time against the estimate once there is some, over it in red', () => {
    const { target, comp } = draw({ time: { own: 150 * 60_000, total: 150 * 60_000 }, running: false, estimate: 120 });
    const bar = target.querySelector<HTMLElement>('.mica-estimate-bar')!;
    expect(bar.textContent).toContain('2h 30m / 2h');
    expect(bar.classList).toContain('over');
    unmount(comp);
  });

  it('shows tracked time alone without an estimate, and nothing with neither', () => {
    let { target, comp } = draw({ time: { own: 90 * 60_000, total: 90 * 60_000 }, running: false });
    expect(target.textContent).toContain('1h 30m');
    expect(target.querySelector('.mica-estimate-bar')).toBeNull();
    unmount(comp);
    ({ target, comp } = draw({ time: null, running: false }));
    expect(target.textContent?.trim()).toBe('');
    unmount(comp);
  });

  it('writes time against the estimate as text in a list column, red past it', () => {
    const { target, comp } = draw({ time: { own: 150 * 60_000, total: 150 * 60_000 }, running: false, estimate: 120, compact: true });
    expect(target.querySelector('.mica-estimate-bar')).toBeNull();
    expect(target.textContent).toContain('2h 30m / 2h');
    // Only the tinted badge takes a color.
    expect(target.querySelector('.mica-badge')!.classList).toContain('soft');
    unmount(comp);
    const under = draw({ time: { own: 90 * 60_000, total: 90 * 60_000 }, running: false, estimate: 120, compact: true });
    expect(under.target.querySelector('.mica-badge')!.classList).toContain('outline');
    unmount(under.comp);
  });
});
