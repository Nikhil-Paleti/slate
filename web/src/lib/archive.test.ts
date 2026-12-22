import { describe, expect, it } from 'vitest';
import { closedAt, ownArchived, projectArchived, taskArchived } from './archive';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { hlc } from './test/fake-server';
import type { LoggedChange } from './types';

function pull(r: Replica, entity: string, id: string, fields: Record<string, unknown>, ms = 1000): void {
  for (const [field, value] of Object.entries(fields)) {
    r.applyRemote({ entity, id, field, value, hlc: hlc(ms++), seq: ms, author: 'Nikhil' } as unknown as LoggedChange, false);
  }
}

function seed(): Replica {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  pull(r, 'interest', 'rl', { name: 'RL', state: 'active' });
  pull(r, 'project', 'ppo', { space_id: 's', name: 'PPO', interest_id: 'rl' });
  pull(r, 'task', 'a', { space_id: 's', title: 'Tune', project_id: 'ppo' });
  pull(r, 'task', 'a1', { space_id: 's', title: 'Clip ratio', project_id: 'ppo', parent_id: 'a' });
  pull(r, 'task', 'b', { space_id: 's', title: 'Read Sutton', interest_id: 'rl' });
  pull(r, 'task', 'c', { space_id: 's', title: 'Groceries' });
  return r;
}

const t = (r: Replica, id: string) => r.tasks.get(id)!;

describe('archive', () => {
  it('starts live', () => {
    const r = seed();
    for (const id of ['a', 'a1', 'b', 'c']) expect(taskArchived(t(r, id), r)).toBe(false);
  });

  it('hides a task with its parent, project or interest', () => {
    const r = seed();
    pull(r, 'task', 'a', { archived_at: 5 }, 2000);
    expect(taskArchived(t(r, 'a1'), r)).toBe(true);
    expect(ownArchived(t(r, 'a1'), r)).toBe(true);
    pull(r, 'task', 'a', { archived_at: null }, 3000);

    pull(r, 'project', 'ppo', { archived_at: 5 }, 4000);
    expect(taskArchived(t(r, 'a'), r)).toBe(true);
    expect(taskArchived(t(r, 'a1'), r)).toBe(true);
    expect(ownArchived(t(r, 'a'), r)).toBe(false);
    expect(taskArchived(t(r, 'b'), r)).toBe(false);
    pull(r, 'project', 'ppo', { archived_at: null }, 5000);

    pull(r, 'interest', 'rl', { state: 'archived' }, 6000);
    expect(projectArchived(r.projects.get('ppo')!, r)).toBe(true);
    expect(taskArchived(t(r, 'a'), r)).toBe(true);
    expect(taskArchived(t(r, 'b'), r)).toBe(true);
    expect(taskArchived(t(r, 'c'), r)).toBe(false);
  });

  it('records when work closes, keeping the first close', () => {
    const r = seed();
    pull(r, 'task', 'c', { status: 'done' }, 7000);
    expect(t(r, 'c').closed).toBe(7000);
    pull(r, 'task', 'c', { status: 'canceled' }, 8000);
    expect(t(r, 'c').closed).toBe(7000);
    expect(closedAt(t(r, 'c'))).toBe(7000);
    pull(r, 'task', 'c', { status: 'todo' }, 9000);
    expect(t(r, 'c').closed).toBeNull();
    expect(closedAt(t(r, 'c'))).toBeNull();
    pull(r, 'project', 'ppo', { status: 'done' }, 10000);
    expect(r.projects.get('ppo')!.closed).toBe(10000);
  });

  it('reads rows kept from before it knew of archiving as live', () => {
    const r = seed();
    const old = { ...t(r, 'c') } as Record<string, unknown>;
    delete old.archived_at;
    delete old.closed;
    expect(taskArchived(old as never, r)).toBe(false);
    expect(closedAt({ status: 'done', updated: 42 })).toBe(42);
  });
});
