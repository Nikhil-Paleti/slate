<script lang="ts">
  // What a card is, before its title: a task's status, or the note mark for
  // one with none. With `priority`, the status takes the priority's color.
  import { Icon, StatusIcon } from 'mica';
  import '../lib/glyphs';
  import type { Task } from '../lib/types';

  let { task, priority = false }: { task: Task; priority?: boolean } = $props();
</script>

{#if task.status}
  <StatusIcon status={task.status} priority={priority ? task.priority : undefined} />
{:else}
  <Icon name="note" size="lg" label="Note" />
{/if}
