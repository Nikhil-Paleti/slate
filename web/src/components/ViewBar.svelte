<script lang="ts" generics="V extends string">
  // The bar under a page's title, the same on every page that lists tasks:
  // the view at the left, the filters after it, and what the rows are
  // grouped by at the end.
  import { Button, Icon, SegmentedControl, type Option } from 'mica';
  import type { Snippet } from 'svelte';
  import type { FilterKind } from '../lib/filters';
  import type { Screen } from '../lib/screen.svelte';
  import FilterMenu from './FilterMenu.svelte';

  let {
    screen,
    views,
    view,
    onview,
    filters,
    end,
  }: {
    screen: Screen;
    /** The views to switch between; with one, there's no switch. */
    views: Option<V>[];
    view: V;
    onview: (view: V) => void;
    filters: readonly FilterKind[];
    /** The Group button, or what takes its place. */
    end?: Snippet;
  } = $props();
  const on = $derived(filters.filter((kind) => screen.filters[kind]?.length).length);
</script>

<div class="view-bar" role="group" aria-label="View">
  {#if views.length > 1}<SegmentedControl label="View" size="sm" options={views} value={view} onchange={onview} />{/if}
  {#if filters.length}
    <div class="filters" role="group" aria-label="Filters">
      <span class="mark"><Icon name="filter" size="lg" /></span>
      {#each filters as kind (kind)}<FilterMenu {screen} {kind} />{/each}
      {#if on > 1}<Button size="sm" variant="ghost" onclick={() => screen.filter({})}>Clear all</Button>{/if}
    </div>
  {/if}
  {#if end}<div class="end">{@render end()}</div>{/if}
</div>

<style>
  .view-bar {
    display: flex;
    align-items: flex-start;
    gap: var(--mica-space-4);
    padding-bottom: var(--mica-space-1);
  }

  .filters {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-1) var(--mica-space-2);
    min-width: 0;
  }

  .end {
    flex: none;
    margin-left: auto;
  }

  /* As high as the buttons beside it, so it sits on their middle. */
  .mark {
    display: grid;
    place-items: center;
    height: var(--mica-control-sm);
    color: var(--mica-on-surface-variant);
  }
</style>
