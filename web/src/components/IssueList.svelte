<script lang="ts">
  import { Button, Kbd, Menu, PageHeader, SegmentedControl, type MenuItem, type Segment } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import type { Layout } from '../lib/ui.svelte';
  import { VIEW_NAMES, type ViewName } from '../lib/view';
  import Board from './Board.svelte';
  import IssueRow from './IssueRow.svelte';
  import PriorityIcon from './icons/PriorityIcon.svelte';
  import StatusIcon from './icons/StatusIcon.svelte';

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

  /** Done and canceled start folded; the rest start open. */
  let unfolded = $state<Record<string, boolean>>({});
  const isOpen = (key: string) => unfolded[key] ?? !(key === 'done' || key === 'canceled');

  /** The project's space as a crumb; a view stands on its own. */
  const breadcrumb = $derived(screen.project ? [{ label: screen.spaceName }] : []);

  const more = $derived<MenuItem[]>([
    ui.groupBy === 'status'
      ? { label: 'Group by priority', onselect: () => ((ui.groupBy = 'priority'), ui.save()) }
      : { label: 'Group by status', onselect: () => ((ui.groupBy = 'status'), ui.save()) },
  ]);

  /** Quick-add, in the project being looked at, like a board column's +. */
  function newIssue() {
    ui.addTo = null;
    ui.adding = '';
  }
</script>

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
        <section>
          <button
            type="button"
            class="group"
            aria-expanded={isOpen(group.key)}
            onclick={() => (unfolded[group.key] = !isOpen(group.key))}
          >
            {#if group.status}<StatusIcon status={group.status} />{/if}
            {#if group.priority !== undefined}<PriorityIcon priority={group.priority} />{/if}
            {group.name}<span class="count">{group.count}</span>
          </button>
          {#if isOpen(group.key)}
            {#each group.rows as row (row.issue.id)}
              <IssueRow
                issue={row.issue}
                key={screen.key(row.issue)}
                child={row.child}
                selected={ui.selected === row.issue.id}
                labels={screen.labelsOf(row.issue)}
                project={screen.project ? undefined : screen.projectOf(row.issue)}
                progress={row.child ? null : screen.progressOf(row.issue)}
                checklist={screen.checklistProgressOf(row.issue)}
                time={screen.timeOf(row.issue)}
                running={screen.running?.issue_id === row.issue.id}
                mark={screen.markOf(row.issue)}
                showSpace={screen.space === 'all'}
                now={screen.now}
                onselect={() => (ui.selected = row.issue.id)}
                onopen={() => (ui.open = row.issue.id)}
              />
            {/each}
          {/if}
        </section>
      {:else}
        <p class="empty">
          {#if screen.session.loaded}Nothing here yet.{:else}Loading your issues…{/if}
        </p>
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

  .group {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 8px 16px;
    /* Opaque enough that rows don't show through while it sticks. */
    background: linear-gradient(var(--mica-gray-3), var(--mica-gray-3)), var(--mica-raised);
    font-weight: 600;
    font-size: 13px;
    border-bottom: 1px solid var(--mica-line);
    text-align: left;
  }

  .count {
    color: var(--mica-text-2);
    font-weight: 400;
  }

  .empty {
    padding: 40px 16px;
    text-align: center;
    color: var(--mica-text-2);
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
