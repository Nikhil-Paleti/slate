import { describe, expect, it } from 'vitest';
import { agentHistory } from './agent-history';
import type { AgentChanges } from './api';
import type { AgentEdit } from './persist';
import { blank, type Task } from './types';

const task = (fields: Partial<Task> = {}): Task => ({ ...blank('task', 't'), title: 'Plan', ...fields });

const own = (field: string, at: number, more: Partial<AgentEdit> = {}): AgentEdit => ({
  key: `task/t/${field}`,
  entity: 'task',
  id: 't',
  field,
  agent: 'claude',
  value: 1,
  prev: 3,
  hadPrev: true,
  created: false,
  at,
  ...more,
});

const change = (field: string, at: number, more: Partial<AgentChanges['changes'][number]> = {}) => ({
  id: at,
  field,
  old: 3 as unknown,
  value: 1 as unknown,
  agent: 'claude',
  hlc: `clock-${at}`,
  at,
  settled: null,
  ...more,
});

/** A device whose newest write to every field has this clock. */
const at = (clock?: string) => ({ clockOf: () => clock });

describe('agentHistory', () => {
  it("keeps to this device's record without the server's list", () => {
    const mine = [own('priority', 5)];
    expect(agentHistory(task(), null, mine, at())).toBe(mine);
  });

  it("takes the server's list, and this device's record only from before it", () => {
    const list = { since: 100, changes: [change('due', 300), change('priority', 200)] };
    const got = agentHistory(task(), list, [own('priority', 200), own('title', 50)], at());
    expect(got.map((e) => [e.field, e.at])).toEqual([
      ['due', 300],
      ['priority', 200],
      ['title', 50],
    ]);
  });

  it('settles a change this device wrote over before the server says so', () => {
    const list = { since: 100, changes: [change('priority', 200)] };
    const settled = (priority: Task['priority'], clock: string) =>
      agentHistory(task({ priority }), list, [], at(clock))[0]!.settled;
    expect(settled(1, 'clock-200')).toBeUndefined();
    expect(settled(3, 'clock-201')).toBe('undone');
    expect(settled(2, 'clock-201')).toBe('changed');
  });

  it('shows a task an agent made as one that can be undone', () => {
    const list = { since: 100, changes: [change('made', 200, { old: null, value: null })] };
    expect(agentHistory(task(), list, [], at('clock-900'))[0]).toMatchObject({ created: true, settled: undefined });
  });
});
