<script lang="ts">
  // A task's or note's status, picked in place.
  import { Icon, Select, StatusIcon } from 'mica';
  import { changeStatus } from '../lib/planning.svelte';
  import type { Screen } from '../lib/screen.svelte';
  import { TASK_STATUSES, type Task, type TaskStatus } from '../lib/types';
  import { STATUS_NAMES } from '../lib/view';

  let { screen, task, id, quiet = false }: { screen: Screen; task: Task; id: string; quiet?: boolean } = $props();

  /** No status makes it a note. */
  const options = [
    ...TASK_STATUSES.map((s) => ({ value: s as TaskStatus | null, label: STATUS_NAMES[s] })),
    { value: null, label: 'Note', hint: 'No status' },
  ];
  /** Counts picks that didn't take: the list is made again after one, or it would keep the pick and not take it twice. */
  let untaken = $state(0);
  function pick(status: TaskStatus | null) {
    screen.session.replica.makeHeld(task.id);
    if (!changeStatus(screen, task, status)) untaken++;
  }
</script>

{#key untaken}
  <Select {id} {quiet} size="sm" label="Status" {options} value={task.status} onchange={pick}>
    {#snippet icon(o)}{#if o.value}<StatusIcon status={o.value} label="" />{:else}<Icon name="note" size="lg" />{/if}{/snippet}
  </Select>
{/key}
