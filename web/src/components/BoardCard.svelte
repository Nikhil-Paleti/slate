<script lang="ts">
  // What goes on a board card; mica's Board draws the card around it.
  import { Badge, CardDisclosure, Checkbox, Icon, ListRow, ParentLine, StatusIcon, TimerToggle } from 'mica';
  import { projectHue } from '../lib/interests';
  import { setStatus } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import { toggleTimer } from '../lib/time';
  import type { Task } from '../lib/types';
  import { dueLabel } from '../lib/view';
  import AgentMark from './AgentMark.svelte';
  import ChecklistCount from './ChecklistCount.svelte';
  import RowArchive from './RowArchive.svelte';
  import TimeBadge from './TimeBadge.svelte';

  let {
    screen,
    task,
    onopenparent,
  }: {
    screen: Screen;
    task: Task;
    /** Opens the parent of a subtask that has a card of its own. */
    onopenparent: (parent: Task) => void;
  } = $props();

  const key = $derived(screen.key(task));
  const due = $derived(dueLabel(task, screen.now));
  const progress = $derived(screen.progressOf(task));
  const checklist = $derived(screen.checklistProgressOf(task));
  const mark = $derived(screen.markOf(task));
  const project = $derived(screen.project ? undefined : screen.projectOf(task));
  const parent = $derived(screen.parentOf(task));
  /** Subtasks to tick in the card, canceled ones left out as in the count. */
  const kids = $derived(progress ? screen.childrenOf(task).filter((k) => k.status !== 'canceled') : []);
  let unfolded = $state(false);

  /** Marks mica's card with data-task, which the app scrolls into view, and lets
   * hovering it show the timer and archive buttons. */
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
  <StatusIcon status={task.status} />
  <span class="key">{key}</span>
  <span class="end">
    {#if mark}<AgentMark edit={mark} now={screen.now.getTime()} />{/if}
    <TimerToggle
      reveal
      size="sm"
      running={screen.timerOn(task.id) !== null}
      label="Timer for {key}"
      onchange={() => toggleTimer(screen.session.replica, task.id, screen.session.replica.clock.now())}
    />
    <RowArchive {screen} {task} />
  </span>
</span>
<span class="title">{task.title || 'Untitled'}</span>
{#if parent}
  <span class="parent">
    <ParentLine tag={screen.key(parent)} title={parent.title || 'Untitled'} onclick={() => onopenparent(parent)} />
  </span>
{/if}
<span class="meta">
  {#each screen.labelsOf(task) as label (label.id)}<Badge color={label.color || 'gray'} size="sm">{label.name}</Badge>{/each}
  {#if checklist}<ChecklistCount progress={checklist} />{/if}
  <TimeBadge
    time={screen.timeOf(task)}
    running={screen.timerOn(task.id) !== null}
    estimate={task.estimate}
    label="Time on {key}"
  />
</span>
<!-- Project and due date on a line of their own, the date at the end, so every card reads the same. -->
{#if project || due}
  <span class="foot">
    {#if project}
      <span class="project" title="Project">
        <span class="hue" style:color={projectHue(screen.session.replica, project)}><Icon name="projects" /></span>
        <span class="name">{project.name}</span>
      </span>
    {/if}
    {#if due}<span class="due" class:urgent={due.urgent} title={task.due ?? undefined}>{due.text}</span>{/if}
  </span>
{/if}
{#if progress}
  <div class="kids">
    <CardDisclosure done={progress.done} total={progress.total} label="Subtasks of {key}" bind:open={unfolded}>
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
    align-items: center;
    gap: var(--mica-space-2);
  }

  .key {
    color: var(--mica-on-surface-variant);
    font: var(--mica-weight-medium) var(--mica-font-size-xs) / 1 var(--mica-font-mono);
    letter-spacing: 0;
  }

  .end {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
    margin-left: auto;
  }

  .title {
    font: var(--mica-type-title-small);
    letter-spacing: var(--mica-tracking-title-small);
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

  .project {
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

  .hue {
    display: inline-flex;
  }

  .urgent {
    color: var(--overdue);
    font-weight: var(--mica-weight-medium);
  }
</style>
