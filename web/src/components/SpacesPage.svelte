<script lang="ts">
  // Every space he's made, with its key. Each row's menu renames it, sets
  // its hours or deletes it; New space adds one. Deleting a space with
  // tasks asks first, since they go with it. With no tasks it just goes,
  // with an Undo.
  import { Button, ConfirmDialog, EmptyState, Icon, IconChip, ListRow, Menu, PageHeader, type MenuItem } from 'mica';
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

  const menuFor = (s: Space): MenuItem[] => [
    { label: 'Rename', onselect: () => (ui.renameSpace = s.id) },
    { label: 'Set hours', onselect: () => (ui.hours = s.id) },
    { separator: true },
    { label: 'Delete', danger: true, onselect: () => askDelete(s) },
  ];

  const tasksLine = (n: number) => (n === 1 ? 'Its 1 task is deleted too.' : `Its ${n} tasks are deleted too.`);
</script>

{#snippet newButton(variant: 'primary' | 'secondary')}
  <Button {variant} onclick={() => (ui.newSpace = true)}>New space</Button>
{/snippet}

<main class="spaces">
  <PageHeader title="Spaces">
    {#snippet actions()}
      {#if screen.spaces.length}{@render newButton('secondary')}{/if}
    {/snippet}
  </PageHeader>

  {#if !screen.spaces.length}
    <EmptyState
      title="No spaces yet"
      description="A space keeps one part of your life's tasks together, like Garden or Side projects."
    >
      {#snippet action()}{@render newButton('primary')}{/snippet}
    </EmptyState>
  {:else}
    {#each screen.spaces as space (space.id)}
      <ListRow class="space" onclick={() => (ui.renameSpace = space.id)}>
        {#snippet leading()}
          <IconChip size="sm">{space.key[0]}</IconChip>
        {/snippet}
        <span class="name">{space.name}</span>
        {#snippet description()}<span class="key">{space.key}</span>{/snippet}
        {#snippet end()}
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
  {/if}
</main>

<ConfirmDialog
  bind:open={() => deleting !== null, (v) => !v && (deleting = null)}
  title="Delete {deleting?.space.name ?? 'space'}?"
  description={deleting ? tasksLine(deleting.tasks) : undefined}
  confirm="Delete space"
  onconfirm={() => deleting && remove(deleting.space)}
/>

<style>
  .spaces {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    position: relative;
    overflow: auto;
    padding-bottom: var(--page-end, 0);
  }
  .key {
    font-family: var(--mica-font-mono);
  }
</style>
