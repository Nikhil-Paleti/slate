<script lang="ts">
  // A page's tasks and notes under their group headings, lined up in columns on wide
  // screens: the list of the Inbox, a topic and a space.
  import { Icon, ListColumns, ListGroup, PriorityIcon, StatusIcon, media } from 'mica';
  import type { Snippet } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import type { Screen } from '../lib/screen.svelte';
  import type { Topic, Task } from '../lib/types';
  import RowArchive from './RowArchive.svelte';
  import TaskRow, { rowColumns } from './TaskRow.svelte';
  import { askPlan } from '../lib/planning.svelte';

  let {
    screen,
    phone = false,
    home,
    topicActions,
  }: {
    screen: Screen;
    phone?: boolean;
    /** Whether each row says which topic or space it is in. */
    home: boolean;
    /** At the end of a topic's heading, when they group by topic. */
    topicActions?: Snippet<[Topic]>;
  } = $props();
  const ui = $derived(screen.ui);
  const wide = new MediaQuery(media('xl'));
  const columns = $derived(wide.current && !phone);
  const shownColumns = $derived(rowColumns(screen, screen.groups.flatMap((g) => g.tasks), home));

  /** Done and canceled start folded; the rest start open. */
  let unfolded = $state<Record<string, boolean>>({});
  const isOpen = (key: string) => unfolded[key] ?? !(key === 'done' || key === 'canceled');

  const shownHome = (task: Task) => (home ? screen.homeOf(task)?.name : undefined);

  function openTask(id: string) {
    ui.selected = id;
    ui.open = id;
  }

</script>

{#snippet groups()}
  {#each screen.groups as group (group.key)}
    <ListGroup
      key={group.key}
      title={group.name}
      count={group.tasks.length}
      sticky
      bind:collapsed={() => !isOpen(group.key), (folded) => (unfolded[group.key] = !folded)}
    >
      {#snippet icon()}
        {#if group.status}<StatusIcon status={group.status} label="" />{:else if group.note}<Icon name="note" size="lg" />{/if}
        {#if group.priority !== undefined}<PriorityIcon priority={group.priority} label="" />{/if}
      {/snippet}
      {#snippet actions()}
        {#if group.topic}{@render topicActions?.(group.topic)}{/if}
      {/snippet}
      {#each group.tasks as task (task.id)}
        <TaskRow
          dragId={task.id}
          {task}
          selected={ui.highlighted === task.id}
          labels={screen.labelsOf(task)}
          home={shownHome(task)}
          checklist={screen.checklistProgressOf(task)}
          time={screen.timeOf(task)}
          onplan={() => askPlan(task)}
          now={screen.now}
          blockers={phone ? [] : screen.blockersOf(task)}
          onopenblocker={(other) => openTask(other.id)}
          related={screen.relatedOf(task)}
          onselect={() => (ui.selected = task.id)}
          onopen={() => (ui.open = task.id)}
          brief={phone}
          {columns}
        >
          {#snippet putAway()}<RowArchive {screen} {task} />{/snippet}
        </TaskRow>
      {/each}
      {#if group.topic && !group.tasks.length}<p class="empty">Nothing open.</p>{/if}
    </ListGroup>
  {/each}
{/snippet}

{#if columns && screen.groups.length}
  <ListColumns columns={shownColumns}>{@render groups()}</ListColumns>
{:else}
  {@render groups()}
{/if}

<style>
  .empty {
    margin: 0;
    padding: var(--mica-space-1) var(--mica-space-4);
    color: var(--mica-on-surface-variant);
  }
</style>
