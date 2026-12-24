<script lang="ts">
  // What goes on a board card; mica's Board draws the card around it.
  import { Badge, CardDisclosure, Checkbox, Icon, ListRow, ParentLine, PriorityIcon } from 'mica';
  import { setStatus } from '../lib/actions';
  import { THEME } from '../lib/color';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote, type Task } from '../lib/types';
  import { dueLabel, firstLine } from '../lib/view';
  import BlockedLine from './BlockedLine.svelte';
  import CardIcon from './CardIcon.svelte';
  import ChecklistCount from './ChecklistCount.svelte';
  import RelatedCount from './RelatedCount.svelte';
  import RowArchive from './RowArchive.svelte';
  import TimeBadge from './TimeBadge.svelte';
  import { PARENT_WORDS, titleOf } from '../lib/names';

  let {
    screen,
    task,
    onopen,
  }: {
    screen: Screen;
    task: Task;
    /** Opens the task in its way, or the parent of a subtask that has a card of its own. */
    onopen: (task: Task) => void;
  } = $props();

  const name = $derived(titleOf(task));
  const note = $derived(isNote(task));
  const due = $derived(note ? null : dueLabel(task, screen.now));
  const progress = $derived(screen.progressOf(task));
  const related = $derived(screen.relatedOf(task));
  const blockers = $derived(screen.blockersOf(task));
  const checklist = $derived(screen.checklistProgressOf(task));
  /** Its topic, or its space with no topic; a topic's own board leaves it out. */
  const home = $derived(screen.topic ? undefined : screen.homeOf(task));
  const parent = $derived(screen.parentOf(task));
  /** Subtasks to tick in the card, canceled ones left out as in the count, and one in the Done column left to it. */
  const kids = $derived(
    progress
      ? screen.childrenOf(task).filter((k) => k.status !== 'canceled' && !(screen.ui.subtasks === 'nested' && screen.hasCard(k.id)))
      : [],
  );
  /** Whether he opened or folded them here; until then, his setting says. */
  let unfolded = $state<boolean | null>(null);

  /** Marks mica's card with data-task, which the app scrolls into view, and lets
   * hovering it show the archive button. */
  function hook(node: HTMLElement) {
    const card = node.closest<HTMLElement>('[data-card]');
    if (!card) return;
    card.dataset.task = task.id;
    card.classList.add('mica-reveal-scope');
    return () => {
      delete card.dataset.task;
      card.classList.remove('mica-reveal-scope');
    };
  }
</script>

<span class="top" {@attach hook}>
  <!-- What its column doesn't say: the priority by status, the status by priority. -->
  {#if !note && screen.groupBy !== 'priority'}<PriorityIcon priority={task.priority} />{:else}<CardIcon {task} />{/if}
  <span class="title">{name}</span>
  <span class="end"><RowArchive {screen} {task} /></span>
</span>
{#if parent}
  <span class="parent">
    <ParentLine tag="" title={titleOf(parent)} labels={PARENT_WORDS} onclick={() => onopen(parent)} />
  </span>
{/if}
{#if blockers.length}<span class="parent"><BlockedLine {blockers} {onopen} /></span>{/if}
{#if note && firstLine(task.description)}<span class="about">{firstLine(task.description)}</span>{/if}
<span class="meta">
  {#each screen.labelsOf(task) as label (label.id)}<Badge color={label.color || 'gray'} size="sm">{label.name}</Badge>{/each}
  {#if checklist}<ChecklistCount progress={checklist} />{/if}
  {#if related}<RelatedCount progress={related} />{/if}
  {#if !note}<TimeBadge time={screen.timeOf(task)} estimate={task.estimate} label="Time on {name}" />{/if}
</span>
<!-- Topic or space and due date on a line of their own, the date at the end, so every card reads the same. -->
{#if home || due}
  <span class="foot">
    {#if home}
      <span class="topic" title={home.topic ? 'Topic' : 'Space'}>
        <Icon name={home.icon} color={THEME} />
        <span class="name">{home.name}</span>
      </span>
    {/if}
    {#if due}<span class="due" class:urgent={due.urgent} title={task.due ?? undefined}>{due.text}</span>{/if}
  </span>
{/if}
{#if progress}
  <div class="kids">
    <CardDisclosure done={progress.done} total={progress.total} label="Subtasks of {name}" bind:open={() => unfolded ?? screen.expandSubtasks, (open) => (unfolded = open)}>
      {#each kids as kid (kid.id)}
        <ListRow size="sm" muted={kid.status === 'done'}>
          {#snippet leading()}
            <Checkbox
              shape="round"
              size="sm"
              checked={kid.status === 'done'}
              aria-label="Done: {kid.title || 'Untitled'}"
              onchange={(on) => setStatus(screen.session.replica, kid, on ? 'done' : 'todo')}
            />
          {/snippet}
          {kid.title || 'Untitled'}
        </ListRow>
      {/each}
    </CardDisclosure>
  </div>
{/if}

<style>
  .top {
    display: flex;
    align-items: flex-start;
    gap: var(--mica-space-2);
  }

  /* On the title's first line, without making a short card taller. */
  .end {
    flex: none;
    margin: -6px -6px -6px auto;
  }

  .title {
    min-width: 0;
    font: var(--mica-type-title-small);
    letter-spacing: var(--mica-tracking-title-small);
    overflow-wrap: anywhere;
  }

  .about {
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
    overflow-wrap: anywhere;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }

  .meta:empty {
    display: none;
  }

  /* The card has an edge of its own, so its rows go without a fill. */
  .kids {
    --mica-list-item-container: transparent;
  }

  .parent,
  .kids {
    display: flex;
    flex-direction: column;
  }

  .foot {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }

  .topic {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .due {
    flex: none;
    margin-left: auto;
  }

  .urgent {
    color: var(--overdue);
    font-weight: var(--mica-weight-medium);
  }
</style>
