import { describe, expect, it } from 'vitest';
import { highlight, matches, searchIssues } from './palette';
import { blank, type Issue } from './types';

const issue = (id: string, title: string, number: number, updated = 0): Issue => ({
  ...blank('issue', id),
  space_id: 'w',
  title,
  number,
  updated,
});

describe('palette', () => {
  it('highlights every word of the query', () => {
    expect(highlight('Profile the sweep', 'sw pro')).toEqual([
      { text: 'Pro', hit: true },
      { text: 'file the ', hit: false },
      { text: 'sw', hit: true },
      { text: 'eep', hit: false },
    ]);
    expect(highlight('Plain', '')).toEqual([{ text: 'Plain', hit: false }]);
  });

  it('matches all words in any order', () => {
    expect(matches('Go to Due soon', 'soon due')).toBe(true);
    expect(matches('Go to Due soon', 'board')).toBe(false);
  });

  it('finds issues by key or title, exact key first', () => {
    const issues = [
      issue('a', 'Fix WRK-4 import', 7, 5),
      issue('b', 'Sweep the logs', 4, 1),
      issue('c', 'Sweep again', 9, 9),
      { ...issue('d', 'Sweep deleted', 10), deleted: true },
    ];
    const key = (i: Issue) => `WRK-${i.number}`;
    expect(searchIssues(issues, key, 'wrk-4').map((f) => f.key)).toEqual(['WRK-4', 'WRK-7']);
    expect(searchIssues(issues, key, 'sweep').map((f) => f.issue.id)).toEqual(['c', 'b']);
    expect(searchIssues(issues, key, '  ')).toEqual([]);
  });
});
