<script lang="ts">
  // Archive at the top of an open task or note, or Unarchive on one that
  // was archived itself. One that's archived with its parent, project or
  // interest comes back with that, so it has no button.
  import { Button, Icon } from 'mica';
  import { taskArchived } from '../lib/archive';
  import { toggleArchive } from '../lib/put-away';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';

  let { screen, task, size = 'sm' }: { screen: Screen; task: Task; size?: 'sm' | 'md' } = $props();
  const archived = $derived(taskArchived(task, screen.session.replica));
</script>

{#if task.archived_at != null}
  <Button variant="ghost" size="sm" title="Unarchive (E)" onclick={() => toggleArchive(screen, task)}>Unarchive</Button>
{:else if !archived}
  <Button variant="ghost" {size} label="Archive" title="Archive (E)" onclick={() => toggleArchive(screen, task)}>
    {#snippet icon()}<Icon name="archive" />{/snippet}
  </Button>
{/if}
