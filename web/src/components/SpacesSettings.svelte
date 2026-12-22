<script lang="ts">
  // Every space he's made, as rows in Settings: its key, its hours and a
  // way to set them. Each row's menu renames or deletes it. Deleting a space
  // with tasks asks first, since they go with it. With no tasks it just
  // goes, with an Undo.
  import { Button, ConfirmDialog, EmptyState, Icon, IconChip, ListRow, Menu, formatDuration, type MenuItem } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import { deleteSpace, taskCount } from '../lib/spaces';
  import type { Space } from '../lib/types';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);

  /** The space waiting on the delete question, with how many tasks go with it. */
  let deleting = $state<{ space: Space; tasks: number } | null>(null);

  function askDelete(s: Space) {
    const tasks = taskCount(replica, s.id);
    if (tasks) deleting = { space: s, tasks };
    else remove(s);
  }

  function remove(s: Space) {
    const undo = deleteSpace(replica, s);
    ui.say(`Deleted ${s.name}`, undo);
  }

  /** One space's hours in a line, like "40h a week, 8h days". */
  function hoursLine(weekly: number | null | undefined, day: number | null | undefined): string {
    const parts = [weekly ? `${formatDuration(weekly)} a week` : '', day ? `${formatDuration(day)} days` : ''];
    return parts.filter(Boolean).join(', ') || 'No hours set';
  }

  const menuFor = (s: Space): MenuItem[] => [
    { label: 'Rename', onselect: () => (ui.renameSpace = s.id) },
    { separator: true },
    { label: 'Delete', danger: true, onselect: () => askDelete(s) },
  ];

  const tasksLine = (n: number) => (n === 1 ? 'Its 1 task is deleted too.' : `Its ${n} tasks are deleted too.`);
</script>

{#if !screen.spaces.length}
  <li>
    <EmptyState
      title="No spaces yet"
      description="A space keeps one part of your life's tasks together, like Garden or Side projects."
    >
      {#snippet action()}<Button variant="primary" onclick={() => (ui.newSpace = true)}>New space</Button>{/snippet}
    </EmptyState>
  </li>
{/if}
{#each screen.spaces as space (space.id)}
  <ListRow class="space" onclick={() => (ui.renameSpace = space.id)}>
    {#snippet leading()}
      <IconChip size="sm">{space.key[0]}</IconChip>
    {/snippet}
    <span class="name">{space.name}</span>
    {#snippet description()}
      <span class="mono">{space.key}</span> · {hoursLine(space.weekly_min, space.day_min)}
    {/snippet}
    {#snippet end()}
      <Button size="sm" onclick={() => (ui.hours = space.id)}>Set hours</Button>
      <Menu label="Actions for {space.name}" items={menuFor(space)} align="end">
        {#snippet trigger(props)}
          <Button {...props as object} variant="ghost" size="sm" label="More for {space.name}">
            {#snippet icon()}<Icon name="more" />{/snippet}
          </Button>
        {/snippet}
      </Menu>
    {/snippet}
  </ListRow>
{/each}

<ConfirmDialog
  bind:open={() => deleting !== null, (v) => !v && (deleting = null)}
  title="Delete {deleting?.space.name ?? 'space'}?"
  description={deleting ? tasksLine(deleting.tasks) : undefined}
  confirm="Delete space"
  onconfirm={() => deleting && remove(deleting.space)}
/>
