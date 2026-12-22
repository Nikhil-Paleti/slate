import { describe, expect, it } from 'vitest';
import { keyProblem, spaceItems, spaceMenuActions, suggestKey } from './spaces';
import type { Space } from './types';
import { Ui } from './ui.svelte';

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

describe('keys', () => {
  const spaces = [space('g', 'Garden', 'GAR'), space('h', 'Home', 'HOME')];

  it('suggests initials for several words and three letters for one', () => {
    expect(suggestKey('Side projects', spaces)).toBe('SP');
    expect(suggestKey('Car', spaces)).toBe('CAR');
    expect(suggestKey('3d printing and more', spaces)).toBe('PAM');
    expect(suggestKey('', spaces)).toBe('');
    expect(suggestKey('!!', spaces)).toBe('');
  });

  it('adds a number when another space has the key, but not for the space itself', () => {
    expect(suggestKey('Garage', spaces)).toBe('GAR2');
    expect(suggestKey('Garage', spaces, 'g')).toBe('GAR');
  });

  it('says what is wrong with a key', () => {
    expect(keyProblem('', spaces)).toBe('Give the space a key.');
    expect(keyProblem('1AB', spaces)).toMatch(/starting with a letter/);
    expect(keyProblem('TOOLONG', spaces)).toMatch(/up to 5/);
    expect(keyProblem('gar', spaces)).toMatch(/capital/);
    expect(keyProblem('GAR', spaces)).toBe('Garden uses GAR already.');
    expect(keyProblem('GAR', spaces, 'g')).toBe('');
    expect(keyProblem('CAR', spaces)).toBe('');
  });
});

describe('spaceMenuActions', () => {
  it('offers New space and Manage spaces', () => {
    const ui = new Ui(null);
    const [make, manage] = spaceMenuActions(ui);
    make!.onselect();
    expect(ui.newSpace).toBe(true);
    manage!.onselect();
    expect(ui.settings).toBe('spaces');
  });
});
