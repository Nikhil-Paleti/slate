import { describe, expect, it } from 'vitest';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { periodDays, review } from './review';
import { dayStartMs } from './week';

const at = (day: string, hour = 12) => dayStartMs(day) + (hour - 4) * 3_600_000;

function seed(): Replica {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  r.edit('space', 'p', { key: 'PER', name: 'Personal' });
  r.edit('interest', 'k', { name: 'Kernels', state: 'active' });
  r.edit('project', 'mm', { space_id: 'p', name: 'Matmul', interest_id: 'k', status: 'done', archived_at: 9 });
  r.edit('task', 'a', { space_id: 'p', project_id: 'mm', title: 'Tile it', status: 'done' });
  r.edit('task', 'b', { space_id: 'p', title: 'Taxes', status: 'done' });
  r.edit('task', 'c', { space_id: 'p', title: 'Dropped', status: 'canceled' });
  r.edit('task', 'old', { space_id: 'p', title: 'Last year', status: 'done' });
  r.edit('task', 'n', { space_id: 'p', project_id: 'mm', title: 'A note', kind: 'note', status: 'done' });
  r.edit('timeentry', 'e', { task_id: 'a', started_at: at('2026-03-02', 3), ended_at: at('2026-03-02', 5) });
  // Closed times come from the server; set them as it would.
  const close = (kind: 'task' | 'project', id: string, ms: number) => {
    const row = (kind === 'task' ? r.tasks : r.projects).get(id)!;
    Object.assign(row, { closed: ms });
  };
  close('task', 'a', at('2026-03-01'));
  close('task', 'b', at('2026-05-01'));
  close('task', 'c', at('2026-05-02'));
  close('task', 'old', at('2025-12-31'));
  close('task', 'n', at('2026-05-01'));
  close('project', 'mm', at('2026-03-02'));
  return r;
}

describe('review', () => {
  it('groups done work by interest then project, with time, cancels and finished projects', () => {
    const r = seed();
    const got = review(r, '2026-01-01', '2026-12-21', at('2026-12-21'));
    expect(got.done).toBe(2);
    expect(got.canceled).toBe(1);
    expect(got.projectsFinished).toBe(1);
    expect(got.timeMs).toBe(2 * 3_600_000);
    expect(got.interests.map((i) => i.interest?.name ?? null)).toEqual(['Kernels', null]);
    const mm = got.interests[0]!.projects[0]!;
    expect(mm.project?.name).toBe('Matmul');
    expect(mm.done.map((t) => t.id)).toEqual(['a']);
    expect(mm.finishedAt).toBe(at('2026-03-02'));
    expect(got.interests[1]!.projects[0]!.done.map((t) => t.id)).toEqual(['b']);
  });

  it('clips time to the period and keeps work outside it out', () => {
    const r = seed();
    const got = review(r, '2026-03-02', '2026-03-31', at('2026-12-21'));
    expect(got.done).toBe(0);
    expect(got.timeMs).toBe(3_600_000);
    expect(got.projectsFinished).toBe(1);
  });

  it('works out the preset periods', () => {
    expect(periodDays('year', '2026-12-21')).toEqual(['2026-01-01', '2026-12-21']);
    expect(periodDays('last_year', '2026-12-21')).toEqual(['2025-01-01', '2025-12-31']);
    expect(periodDays('months_6', '2026-12-21')).toEqual(['2026-06-22', '2026-12-21']);
    expect(periodDays('months_12', '2026-12-21')).toEqual(['2025-12-22', '2026-12-21']);
  });
});
