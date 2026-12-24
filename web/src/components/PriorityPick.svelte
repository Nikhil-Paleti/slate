<script lang="ts">
  // A task's priority, picked in place.
  import { PriorityIcon, Select } from 'mica';
  import * as act from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';
  import { PRIORITY_NAMES, PRIORITY_ORDER } from '../lib/view';

  let { screen, task, id }: { screen: Screen; task: Task; id: string } = $props();

  const options = PRIORITY_ORDER.map((p) => ({ value: p, label: PRIORITY_NAMES[p] }));
</script>

<Select
  {id}
  size="sm"
  label="Priority"
  {options}
  value={task.priority}
  onchange={(v) => act.setPriority(screen.session.replica, task, v)}
>
  {#snippet icon(o)}<PriorityIcon priority={o.value} />{/snippet}
</Select>
