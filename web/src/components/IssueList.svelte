<script lang="ts">
  import type { Screen } from '../lib/screen.svelte';
  import { VIEW_NAMES, type ViewName } from '../lib/view';
  import Board from './Board.svelte';
  import IssueRow from './IssueRow.svelte';
  import PriorityIcon from './icons/PriorityIcon.svelte';
  import StatusIcon from './icons/StatusIcon.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const VIEWS: ViewName[] = ['all', 'in_progress', 'due_soon', 'agents'];
  const ui = $derived(screen.ui);

  /** Done and canceled start folded; the rest start open. */
  let unfolded = $state<Record<string, boolean>>({});
  const isOpen = (key: string) => unfolded[key] ?? !(key === 'done' || key === 'canceled');
</script>

<main class="list">
  <header>
    <h1><span class="crumb">{screen.spaceName} ›</span> {screen.title}</h1>
    {#if !phone}
      <div class="seg" role="group" aria-label="Layout">
        <button type="button" class:on={ui.layout === 'list'} onclick={() => ((ui.layout = 'list'), ui.save())}>
          List <span class="kbd">L</span>
        </button>
        <button type="button" class:on={ui.layout === 'board'} onclick={() => ((ui.layout = 'board'), ui.save())}>
          Board <span class="kbd">B</span>
        </button>
      </div>
    {/if}
    <div class="seg" role="group" aria-label="Group by">
      <button type="button" class:on={ui.groupBy === 'status'} onclick={() => ((ui.groupBy = 'status'), ui.save())}>
        Status
      </button>
      <button type="button" class:on={ui.groupBy === 'priority'} onclick={() => ((ui.groupBy = 'priority'), ui.save())}>
        Priority
      </button>
    </div>
  </header>

  {#if phone}
    <div class="views" role="group" aria-label="Views">
      {#each VIEWS as view (view)}
        <button type="button" class:on={!screen.project && ui.view === view} onclick={() => ui.showView(view)}>
          {VIEW_NAMES[view]}
        </button>
      {/each}
    </div>
  {/if}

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
        <span class="right"><span class="kbd">⇧</span> + arrows move a card without the mouse</span>
      {:else}
        <span><span class="kbd">J</span> <span class="kbd">K</span> move</span>
        <span><span class="kbd">↵</span> open</span>
        <span><span class="kbd">S</span> status</span>
        <span><span class="kbd">P</span> priority</span>
        <span>
          {#each screen.spaces as _, n (n)}<span class="kbd">{n + 1}</span>{' '}{/each}<span class="kbd">{screen.spaces.length + 1}</span>
          space
        </span>
      {/if}
    </footer>
  {/if}
</main>

<style>
  .views {
    display: flex;
    gap: 6px;
    padding: 8px 12px;
    overflow-x: auto;
    border-bottom: 1px solid var(--mica-line);
    scrollbar-width: none;
  }

  .views button {
    flex: none;
    padding: 5px 12px;
    border-radius: 999px;
    background: var(--mica-gray-3);
    font-size: var(--mica-font-size-sm);
    font-weight: 500;
    color: var(--mica-text-2);
  }

  .views button.on {
    background: var(--mica-text);
    color: var(--mica-raised);
  }

  .list {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    background: var(--mica-raised);
  }

  header {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 16px;
    border-bottom: 1px solid var(--mica-line);
    min-height: 52px;
  }

  h1 {
    margin: 0 auto 0 0;
    font-size: var(--mica-font-size-lg);
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .crumb {
    font-weight: 400;
    color: var(--mica-text-2);
  }

  .seg {
    display: flex;
    padding: 2px;
    border-radius: 9px;
    background: var(--mica-gray-3);
    gap: 2px;
  }

  .seg button {
    padding: 5px 10px;
    border-radius: 7px;
    font-size: var(--mica-font-size-sm);
    font-weight: 500;
    color: var(--mica-text-2);
  }

  .seg button.on {
    background: var(--mica-raised);
    color: var(--mica-text);
    box-shadow: var(--mica-shadow-sm);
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
