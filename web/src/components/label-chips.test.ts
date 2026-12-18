// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it } from 'vitest';
import type { Label } from '../lib/types';
import LabelChips from './LabelChips.svelte';

const label = (id: string, name: string, color = 'blue') => ({ id, name, color }) as unknown as Label;

describe('label chips', () => {
  it('draws each label whole and names them all on hover', () => {
    const target = document.createElement('div');
    document.body.append(target);
    const labels = [label('a', 'backend'), label('b', 'design', 'purple'), label('c', 'urgent', 'red')];
    const comp = mount(LabelChips, { target, props: { labels } });
    flushSync();
    const chips = [...target.querySelectorAll('.line .mica-badge')].map((b) => b.textContent?.trim());
    expect(chips).toEqual(['backend', 'design', 'urgent']);
    expect(target.querySelector('.label-chips')?.getAttribute('title')).toBe('backend, design, urgent');
    // Nothing is hidden while they all fit (with no layout here, all of them do).
    expect(target.textContent).not.toContain('+');
    unmount(comp);
  });
});
