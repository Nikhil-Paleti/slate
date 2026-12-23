import { describe, expect, it } from 'vitest';
import { blank, type Task } from './types';
import { upcoming } from './upcoming';

const NOW = new Date(2026, 11, 6, 9);
const task = (id: string, f: Partial<Task>): Task => ({ ...blank('task', id), status: 'todo', ...f });

describe('upcoming', () => {
  it('groups what is dated from today on by day, each task on its plan day or else its due day', () => {
    const days = upcoming(
      [
        task('later', { due: '2027-03-01' }),
        task('call', { do_on: '2026-12-07', do_at: '15:00' }),
        task('gym', { do_on: '2026-12-07', do_at: '07:30' }),
        task('rent', { due: '2026-12-07' }),
        task('moved', { due: '2026-12-06', do_on: '2026-12-09' }),
        task('now', { due: '2026-12-06' }),
        task('past', { do_on: '2026-12-01' }),
        task('done', { do_on: '2026-12-07', status: 'done' }),
        task('undated', { priority: 1 }),
      ],
      NOW,
    );
    expect(days.map((d) => [d.date, d.name, d.tasks.map((i) => i.id)])).toEqual([
      ['2026-12-06', 'Today', ['now']],
      ['2026-12-07', 'Tomorrow', ['gym', 'call', 'rent']],
      ['2026-12-09', 'Wednesday, December 9', ['moved']],
      ['2027-03-01', 'Monday, March 1', ['later']],
    ]);
  });

  it('shows a task on each day it takes, from today on', () => {
    const days = upcoming([task('shed', { do_on: '2026-12-05', do_until: '2026-12-08', due: '2026-12-20' })], NOW);
    expect(days.map((d) => d.date)).toEqual(['2026-12-06', '2026-12-07', '2026-12-08']);
  });

  it('is empty with nothing dated ahead', () => {
    expect(upcoming([task('x', {})], NOW)).toEqual([]);
  });
});
