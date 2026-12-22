// What agents changed on a task, for its History: the server's list, the
// same on every device, or this device's own record while the server's isn't
// here (offline, or a server from before it kept one).

import type { AgentChanges } from './api';
import { msOf } from './hlc';
import type { AgentEdit } from './persist';
import { sameValue, type Replica } from './replica.svelte';
import type { Task } from './types';

/**
 * A task's agent changes, newest first. `own` is this device's record: with
 * the server's list, it only fills in the time before the server kept one,
 * and what an agent did to a listed field since the list came.
 */
export function agentHistory(
  task: Task,
  list: AgentChanges | null,
  own: AgentEdit[],
  r: Pick<Replica, 'clockOf'>,
): AgentEdit[] {
  if (!list) return own;
  const kept = list.changes.map((c): AgentEdit => {
    const made = c.field === 'made';
    // The same agent at the field again, seen here before the server's list says so.
    const newer = c.settled || made ? undefined : own.find((e) => repeats(e, c, r));
    return {
      key: `server/${c.id}`,
      entity: 'task',
      id: task.id,
      field: c.field,
      agent: c.agent,
      value: newer ? newer.value : c.value,
      prev: c.old,
      hadPrev: !made,
      created: made,
      at: newer ? newer.at : c.at,
      settled: c.settled ?? (made || newer ? undefined : sinceThen(task, c, r)),
    };
  });
  return [...kept, ...own.filter((e) => e.at < list.since)].sort((a, b) => b.at - a.at);
}

/** Whether this device saw the same agent write the field again since, and that write still stands. */
function repeats(
  e: AgentEdit,
  c: AgentChanges['changes'][number],
  r: Pick<Replica, 'clockOf'>,
): boolean {
  if (e.field !== c.field || e.agent !== c.agent || e.settled || e.at <= c.at) return false;
  const clock = r.clockOf('task', e.id, c.field);
  return clock !== undefined && msOf(clock) === e.at;
}

/** What a newer write on this device did to a change the server's list still shows standing. */
function sinceThen(
  task: Task,
  c: AgentChanges['changes'][number],
  r: Pick<Replica, 'clockOf'>,
): AgentEdit['settled'] {
  const clock = r.clockOf('task', task.id, c.field);
  if (clock === undefined || clock <= c.hlc) return undefined;
  return sameValue((task as unknown as Record<string, unknown>)[c.field], c.old) ? 'undone' : 'changed';
}
