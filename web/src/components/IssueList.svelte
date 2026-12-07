<script lang="ts">
  import {
    Button,
    EmptyState,
    Kbd,
    ListGroup,
    Menu,
    PageHeader,
    PriorityIcon,
    SegmentedControl,
    StatusIcon,
    type MenuItem,
    type Segment,
  } from 'mica';
  import { isTyping, plain } from '../lib/keys';
  import type { Screen } from '../lib/screen.svelte';
  import type { Issue } from '../lib/types';
  import type { Layout } from '../lib/ui.svelte';
  import { VIEW_NAMES, type ViewName } from '../lib/view';
  import Board from './Board.svelte';
  import IssueRow from './IssueRow.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const VIEWS: Segment<ViewName>[] = (['all', 'in_progress', 'due_soon', 'agents'] as const).map((v) => ({
    value: v,
    label: VIEW_NAMES[v],
  }));
  const LAYOUTS: Segment<Layout>[] = [
    { value: 'list', label: 'List', hint: 'L' },
    { value: 'board', label: 'Board', hint: 'B' },
  ];
  const ui = $derived(screen.ui);

  /** What an empty view was looking for. */
  const MISSING: Record<ViewName, string> = {
    all: '',
    in_progress: 'Nothing is in progress right now.',
    due_soon: 'Nothing open is due in the next week.',
    agents: 'No agent has changed an issue here.',
  };

  /** Done and canceled start folded; the rest start open. */
  let unfolded = $state<Record<string, boolean>>({});
  const isOpen = (key: string) => unfolded[key] ?? !(key === 'done' || key === 'canceled');

  /** The project's space as a crumb; a view stands on its own. */
  const breadcrumb = $derived(screen.project ? [{ label: screen.spaceName }] : []);

  /** View options: how rows group and where sub-issues sit, each choice ticked. */
  const more = $derived<MenuItem[]>([
    {
      label: 'Group by status',
      radio: true,
      checked: ui.groupBy === 'status',
      onselect: () => ((ui.groupBy = 'status'), ui.save()),
    },
    {
      label: 'Group by priority',
      radio: true,
      checked: ui.groupBy === 'priority',
      onselect: () => ((ui.groupBy = 'priority'), ui.save()),
    },
    { separator: true },
    {
      label: 'Nest sub-issues under parents',
      radio: true,
      checked: ui.subtasks === 'nested',
      onselect: () => ((ui.subtasks = 'nested'), ui.save()),
    },
    {
      label: 'Show sub-issues separately',
      radio: true,
      checked: ui.subtasks === 'separate',
      onselect: () => ((ui.subtasks = 'separate'), ui.save()),
    },
  ]);

  function openIssue(id: string) {
    ui.selected = id;
    ui.open = id;
  }

  /** Left on a sub-issue's row: select its parent and move focus there. */
  function toParent(issue: Issue) {
    if (!issue.parent_id) return;
    ui.selected = issue.parent_id;
    document.querySelector<HTMLElement>(`[data-issue="${CSS.escape(issue.parent_id)}"] .open`)?.focus();
  }

  /** Left and Right fold the selected row's sub-issues, as they do on a focused row. */
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    if (e.defaultPrevented || e.shiftKey || !plain(e) || isTyping(e)) return;
    if (ui.layout === 'board' && !phone) return;
    if (ui.open || ui.palette || ui.adding !== null || ui.settings) return;
    if (screen.foldSelected(e.key)) e.preventDefault();
  }

  /** Quick-add, in the project being looked at, like a board column's +. */
  function newIssue() {
    ui.addTo = null;
    ui.adding = '';
  }
</script>

<svelte:window {onkeydown} />

<main class="list">
  <PageHeader title={screen.title} {breadcrumb}>
    {#snippet actions()}
      {#if !phone}
        <SegmentedControl
          label="Layout"
          size="sm"
          options={LAYOUTS}
          value={ui.layout}
          onchange={(layout) => ((ui.layout = layout), ui.save())}
        />
      {/if}
      <Menu label="View options" items={more} align="end">
        {#snippet trigger(props)}
          <Button {...props as object} variant="ghost" size="sm">More</Button>
        {/snippet}
      </Menu>
      {#if !phone}<Button size="sm" shortcut="C" onclick={newIssue}>New issue</Button>{/if}
    {/snippet}
    {#snippet below()}
      {#if phone}
        <div class="views">
          <SegmentedControl
            label="Views"
            size="sm"
            options={VIEWS}
            value={screen.project ? undefined : ui.view}
            onchange={(view) => ui.showView(view)}
          />
        </div>
      {/if}
    {/snippet}
  </PageHeader>

  {#if ui.layout === 'board' && !phone}
    <Board {screen} />
  {:else}
    <div class="rows">
      {#each screen.groups as group (group.key)}
        <ListGroup
          title={group.name}
          count={group.count}
          sticky
          bind:collapsed={() => !isOpen(group.key), (folded) => (unfolded[group.key] = !folded)}
        >
          {#snippet icon()}
            {#if group.status}<StatusIcon status={group.status} label="" />{/if}
            {#if group.priority !== undefined}<PriorityIcon priority={group.priority} label="" />{/if}
          {/snippet}
          {#each group.rows as row (row.issue.id)}
            {@const parent = row.away ? screen.parentOf(row.issue) : undefined}
            <IssueRow
              issue={row.issue}
              key={screen.key(row.issue)}
              child={row.child}
              selected={ui.selected === row.issue.id}
              labels={screen.labelsOf(row.issue)}
              project={screen.project ? undefined : screen.projectOf(row.issue)}
              progress={screen.progressOf(row.issue)}
              checklist={screen.checklistProgressOf(row.issue)}
              time={screen.timeOf(row.issue)}
              running={screen.running?.issue_id === row.issue.id}
              mark={screen.markOf(row.issue)}
              showSpace={screen.space === 'all'}
              now={screen.now}
              tree={ui.subtasks === 'nested'}
              expanded={row.kids ? !screen.folded.has(row.issue.id) : undefined}
              ontoggle={(open) => screen.fold(row.issue.id, !open)}
              onparent={() => toParent(row.issue)}
              parent={parent ? { key: screen.key(parent), title: parent.title || 'Untitled' } : null}
              onopenparent={() => parent && openIssue(parent.id)}
              onselect={() => (ui.selected = row.issue.id)}
              onopen={() => (ui.open = row.issue.id)}
            />
          {/each}
        </ListGroup>
      {:else}
        {#if screen.empty === 'loading'}
          <EmptyState title="Loading your issues…" />
        {:else if screen.empty === 'filtered'}
          <EmptyState title="No issues match" description={MISSING[ui.view]}>
            {#snippet action()}<Button onclick={() => ui.showView('all')}>Show all issues</Button>{/snippet}
          </EmptyState>
        {:else if screen.empty === 'done'}
          <EmptyState title="Nothing left to do" description="Every issue here is done. Nice work." />
        {:else}
          <EmptyState
            title="No issues yet"
            description={screen.project
              ? `Issues you add to ${screen.project.name} show up here.`
              : 'Issues you add show up here.'}
          >
            {#snippet action()}<Button variant="primary" shortcut="C" onclick={newIssue}>New issue</Button>{/snippet}
          </EmptyState>
        {/if}
      {/each}
    </div>
  {/if}

  {#if !phone}
    <footer aria-hidden="true">
      {#if ui.layout === 'board'}
        <span>Drag a card to change its {ui.groupBy}. Done issues stay on the list.</span>
        <span class="right"><Kbd keys="⇧" variant="outline" /> + arrows move a card without the mouse</span>
      {:else}
        <span><Kbd keys="J" variant="outline" /> <Kbd keys="K" variant="outline" /> move</span>
        <span><Kbd keys="↵" variant="outline" /> open</span>
        <span><Kbd keys="S" variant="outline" /> status</span>
        <span><Kbd keys="P" variant="outline" /> priority</span>
        <span>
          {#each screen.spaces as _, n (n)}<Kbd keys={String(n + 1)} variant="outline" />{' '}{/each}<Kbd
            keys={String(screen.spaces.length + 1)}
            variant="outline"
          />
          space
        </span>
      {/if}
    </footer>
  {/if}
</main>

<style>
  .views {
    overflow-x: auto;
    scrollbar-width: none;
  }

  .list {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--mica-raised);
  }

  .rows {
    flex: 1;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .right {
    margin-left: auto;
  }

  footer {
    display: flex;
    gap: 16px;
    padding: 8px 16px;
    border-top: 1px solid var(--mica-line);
    font-size: 12px;
    color: var(--mica-text-2);
  }
</style>
