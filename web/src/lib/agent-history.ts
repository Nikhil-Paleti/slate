// What agents changed on a task, for its History: the server's list, the
// same on every device, or this device's own record while the server's isn't
// here (offline, or a server from before it kept one).

import type { AgentChanges } from './api';
import type { AgentEdit } from './persist';
import { sameValue, type Replica } from './replica.svelte';
import type { Task } from './types';

/**
 * A task's agent changes, newest first. `own` is this device's record: with
 * the server's list, it only fills in the time before the server kept one.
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
    return {
      key: `server/${c.id}`,
      entity: 'task',
      id: task.id,
      field: c.field,
      agent: c.agent,
      value: c.value,
      prev: c.old,
      hadPrev: !made,
      created: made,
      at: c.at,
      settled: c.settled ?? (made ? undefined : sinceThen(task, c, r)),
    };
  });
  return [...kept, ...own.filter((e) => e.at < list.since)].sort((a, b) => b.at - a.at);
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
