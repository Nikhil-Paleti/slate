<script lang="ts">
  // What goes on a board card; mica's Board draws the card around it.
  import { Badge, CardDisclosure, Checkbox, ListRow, ParentLine, StatusIcon } from 'mica';
  import { setStatus } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import type { Issue } from '../lib/types';
  import { dueLabel } from '../lib/view';
  import AgentMark from './AgentMark.svelte';
  import ChecklistCount from './ChecklistCount.svelte';
  import TimeBadge from './TimeBadge.svelte';

  let {
    screen,
    issue,
    onopen,
    onopenparent,
  }: {
    screen: Screen;
    issue: Issue;
    /** Opens the issue: a tap on touch screens, where the board doesn't drag. */
    onopen: () => void;
    /** Opens the parent of a sub-issue that has a card of its own. */
    onopenparent: (parent: Issue) => void;
  } = $props();

  const key = $derived(screen.key(issue));
  const due = $derived(dueLabel(issue, screen.now));
  const progress = $derived(screen.progressOf(issue));
  const checklist = $derived(screen.checklistProgressOf(issue));
  const mark = $derived(screen.markOf(issue));
  const project = $derived(screen.project ? undefined : screen.projectOf(issue));
  const parent = $derived(screen.parentOf(issue));
  /** Sub-issues to tick in the card, canceled ones left out as in the count. */
  const kids = $derived(progress ? screen.childrenOf(issue).filter((k) => k.status !== 'canceled') : []);
  let unfolded = $state(false);

  /**
   * Keys pressed in the card's sub-list stay there: the board would take
   * Enter, Space and the arrows as opening or moving the whole card.
   */
  function keepKeys(e: KeyboardEvent) {
    if (e.key === 'Enter' || e.key === ' ' || e.key.startsWith('Arrow')) e.stopPropagation();
  }

  /**
   * Marks mica's card with data-issue, which the app scrolls into view, and
   * opens it on a tap: the board leaves touch to scrolling.
   */
  function hook(node: HTMLElement) {
    const card = node.closest<HTMLElement>('[data-card]');
    if (!card) return;
    card.dataset.issue = issue.id;
    let touch = false;
    const down = (e: PointerEvent) => (touch = e.pointerType === 'touch');
    const click = (e: MouseEvent) => {
      if (touch && !(e.target as Element).closest('button, a, input, label, [data-no-drag]')) onopen();
      touch = false;
    };
    card.addEventListener('pointerdown', down);
    card.addEventListener('click', click);
    return () => {
      card.removeEventListener('pointerdown', down);
      card.removeEventListener('click', click);
      delete card.dataset.issue;
    };
  }
</script>

<span class="top" {@attach hook}>
  <StatusIcon status={issue.status} />
  <span class="key">{key}</span>
  {#if mark}<span class="agent"><AgentMark edit={mark} now={screen.now.getTime()} /></span>{/if}
</span>
<span class="title">{issue.title || 'Untitled'}</span>
{#if parent}
  <span class="parent" onkeydown={keepKeys} role="presentation">
    <ParentLine tag={screen.key(parent)} title={parent.title || 'Untitled'} onclick={() => onopenparent(parent)} />
  </span>
{/if}
<span class="meta">
  {#each screen.labelsOf(issue) as label (label.id)}<Badge color={label.color || 'gray'} size="sm">{label.name}</Badge>{/each}
  {#if checklist}<ChecklistCount progress={checklist} />{/if}
  <TimeBadge time={screen.timeOf(issue)} running={screen.running?.issue_id === issue.id} />
  {#if project}<span>{project.name}</span>{/if}
  {#if due}<span class:urgent={due.urgent}>{due.text}</span>{/if}
</span>
{#if progress}
  <div class="kids" onkeydown={keepKeys} role="presentation">
    <CardDisclosure done={progress.done} total={progress.total} label="Sub-issues of {key}" bind:open={unfolded}>
      {#each kids as kid (kid.id)}
        <ListRow size="sm" muted={kid.status === 'done'}>
          {#snippet leading()}
            <Checkbox
              shape="round"
              size="sm"
              checked={kid.status === 'done'}
              aria-label="Done: {kid.title || 'Untitled'}"
              onchange={(e) => setStatus(screen.session.replica, kid, e.currentTarget.checked ? 'done' : 'todo')}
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
    color: var(--mica-text-2);
    font: var(--mica-weight-medium) var(--mica-font-size-xs) / 1 var(--mica-font-mono);
  }

  .agent {
    margin-left: auto;
  }

  .title {
    font-weight: var(--mica-weight-medium);
    overflow-wrap: anywhere;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    color: var(--mica-text-2);
    font: var(--mica-type-small);
  }

  .meta:empty {
    display: none;
  }

  .parent,
  .kids {
    display: flex;
    flex-direction: column;
  }

  .urgent {
    color: var(--overdue);
    font-weight: var(--mica-weight-medium);
  }
</style>
