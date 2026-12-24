<script lang="ts">
  // A task's history as one quiet line: when it last changed, and when it was
  // made. With changes by agents it unfolds, to look at each and undo it.
  import { Button, Icon, ListGroup, ListRow, RelativeTime } from 'mica';
  import type { AgentEdit } from '../lib/persist';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';
  import { agentEditText, dayLabel } from '../lib/view';

  let { screen, task, marks }: { screen: Screen; task: Task; /** What agents changed, newest first. */ marks: AgentEdit[] } = $props();

  let open = $state(false);
  /** The agent that made the last change: what it changed is dated as the task is, give or take. */
  const lastBy = $derived(marks[0] && Math.abs(marks[0].at - task.updated) < 2000 ? marks[0].agent : null);
</script>

<ListGroup aria-label="History">
  <ListRow size="sm" muted class="history" trigger={marks.length ? { 'aria-expanded': open, onclick: () => (open = !open) } : undefined}>
    {#if task.updated > task.created}{lastBy ? `${lastBy} changed this` : 'Changed'} <RelativeTime value={task.updated} />{' · '}{/if}Created {dayLabel(task.created, screen.now)}
    {#snippet end()}{#if marks.length}<Icon name={open ? 'chevron-up' : 'chevron-down'} />{/if}{/snippet}
  </ListRow>
  {#if open}
    {#each marks as m (m.key)}
      <ListRow size="sm">
        {#snippet leading()}<Icon name="bot" />{/snippet}
        {agentEditText(m)}
        {#snippet description()}{m.agent} · <RelativeTime value={m.at} />{#if m.settled === 'undone'} · undone{/if}{/snippet}
        {#snippet end()}
          {#if !m.settled}
            <Button variant="ghost" size="sm" onclick={() => screen.session.replica.undoAgentEdit(m)}>Undo</Button>
          {/if}
        {/snippet}
      </ListRow>
    {/each}
  {/if}
</ListGroup>
