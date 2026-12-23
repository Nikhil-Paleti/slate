// Moving a task to another topic from the keyboard: the choices the
// picker lists, and the move itself with a note on what it changed.

import { topicArchived } from './archive';
import { setTopic } from './actions';
import type { Replica } from './replica.svelte';
import type { Topic, Task } from './types';
import { visible } from './view';

export interface Choice {
  /** A topic's id, or null for none. */
  value: string | null;
  label: string;
}

const open = (p: Topic) => p.status !== 'done' && p.status !== 'canceled';

/** No topic, then the open topics, and the task's own even when it's closed. */
export function topicChoices(r: Replica, task: Task): Choice[] {
  return [
    { value: null, label: 'No topic' },
    ...visible(r.topics.values())
      .filter((p) => (open(p) && !topicArchived(p, r)) || p.id === task.topic_id)
      .map((p) => ({ value: p.id, label: p.name })),
  ];
}

/** Moves the task. Returns a line that says where it went, or null when nothing changed. */
export function moveTask(r: Replica, task: Task, to: string | null): string | null {
  if (task.topic_id === to) return null;
  setTopic(r, task, to);
  return to ? `Moved to ${r.topics.get(to)?.name ?? 'its topic'}.` : 'Took it out of its topic.';
}
