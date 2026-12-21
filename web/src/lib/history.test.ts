import { describe, expect, it } from 'vitest';
import { searchHistory, snippetOf, wordRanges, type HistoryQuery } from './history';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';

function seed(): Replica {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  r.edit('space', 'p', { key: 'PER', name: 'Personal' });
  r.edit('interest', 'k', { name: 'Kernels', state: 'active' });
  r.edit('project', 'mm', { space_id: 'p', name: 'Matmul', description: 'A tiling study', interest_id: 'k' });
  r.edit('task', 'a', { space_id: 'p', project_id: 'mm', title: 'Write a tiled kernel', status: 'done' });
  r.edit('task', 'b', { space_id: 'p', title: 'Old sketch', description: 'intro\nTiles on paper', archived_at: 5 });
  r.edit('task', 'n', { space_id: 'p', project_id: 'mm', title: 'CUTLASS docs', kind: 'note' });
  r.edit('checkitem', 'c', { task_id: 'n', text: 'Read the tiling chapter' });
  r.edit('task', 'g', { space_id: 'p', title: 'Groceries' });
  return r;
}

const q = (over: Partial<HistoryQuery>): HistoryQuery => ({
  text: '',
  space: 'all',
  kind: null,
  project: null,
  interest: null,
  showing: 'all',
  from: null,
  to: null,
  ...over,
});

const ids = (hits: ReturnType<typeof searchHistory>) => hits.map((h) => h.task?.id ?? h.project!.id);

describe('history search', () => {
  it('finds tasks, notes and projects by any of their text, archived last', () => {
    const r = seed();
    const hits = searchHistory(r, q({ text: 'til' }));
    expect(ids(hits).sort()).toEqual(['a', 'b', 'mm', 'n']);
    expect(ids(hits).at(-1)).toBe('b');
    expect(hits.find((h) => h.task?.id === 'b')!.snippet).toBe('Tiles on paper');
    expect(hits.find((h) => h.task?.id === 'n')!.snippet).toBe('Read the tiling chapter');
    expect(hits.find((h) => h.task?.id === 'a')!.snippet).toBeNull();
  });

  it('filters by what it shows, kind, project and interest', () => {
    const r = seed();
    expect(ids(searchHistory(r, q({ showing: 'archived' })))).toEqual(['b']);
    expect(ids(searchHistory(r, q({ text: 'til', showing: 'live' }))).sort()).toEqual(['a', 'mm', 'n']);
    expect(ids(searchHistory(r, q({ text: 'til', kind: 'note' })))).toEqual(['n']);
    expect(ids(searchHistory(r, q({ text: 'til', kind: 'project' })))).toEqual(['mm']);
    expect(ids(searchHistory(r, q({ text: 'til', interest: 'k' }))).sort()).toEqual(['a', 'mm', 'n']);
    expect(ids(searchHistory(r, q({ text: 'til', project: 'mm', kind: 'task' })))).toEqual(['a']);
    expect(searchHistory(r, q({ text: 'til', to: '2001-01-01' }))).toEqual([]);
  });

  it('cuts a long line around the match', () => {
    const long = `${'x '.repeat(100)}needle ${'y '.repeat(100)}`;
    const s = snippetOf(long, 'needle')!;
    expect(s).toContain('needle');
    expect(s.length).toBeLessThan(140);
    expect(snippetOf('nothing here', 'needle')).toBeNull();
  });

  it('marks every word it found, joined where they touch', () => {
    expect(wordRanges('Tiled tiles', 'til')).toEqual([[0, 3], [6, 9]]);
    expect(wordRanges('abcdef', 'abc cde')).toEqual([[0, 5]]);
    expect(wordRanges('abc', '')).toEqual([]);
  });
});
