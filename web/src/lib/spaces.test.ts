import { describe, expect, it } from 'vitest';
import { spaceItems } from './spaces';
import type { Space } from './types';

const space = (id: string, name: string, key: string): Space =>
  ({ id, name, key, position: '', weekly_min: null, day_min: null, deleted: false }) as Space;

describe('spaceItems', () => {
  it('lists each space with its key, then All spaces', () => {
    expect(spaceItems([space('w', 'Garden', 'GDN'), space('p', 'Home', 'HOME')])).toEqual([
      { value: 'w', label: 'Garden', hint: 'GDN' },
      { value: 'p', label: 'Home', hint: 'HOME' },
      { separator: true },
      { value: 'all', label: 'All spaces', icon: 'list' },
    ]);
  });

  it('is empty with no spaces, so the switcher says none yet', () => {
    expect(spaceItems([])).toEqual([]);
  });
});
