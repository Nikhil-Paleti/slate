<script lang="ts">
  // The bar under a page's title, the same on every page that lists tasks:
  // the view at the left, the filters after it, and what the rows are
  // grouped by at the end. On a phone the filters go under the other two and
  // slide sideways, the ones that are on first.
  import { Button, Icon, SegmentedControl, type Option } from 'mica';
  import type { Snippet } from 'svelte';
  import type { FilterKind } from '../lib/filters';
  import type { Screen } from '../lib/screen.svelte';
  import type { View } from '../lib/ui.svelte';
  import FilterMenu from './FilterMenu.svelte';

  let {
    screen,
    views,
    view,
    onview,
    phone = false,
    end,
  }: {
    screen: Screen;
    /** The views to switch between; with one, there's no switch. */
    views: Option<View>[];
    view: View;
    onview: (view: View) => void;
    phone?: boolean;
    /** The Group button, or what takes its place. */
    end?: Snippet;
  } = $props();
  const filters = $derived(screen.filterKinds(view).filter((kind) => screen.filterOptions(kind, view).length));
  const isOn = (kind: FilterKind) => !!screen.filters[kind]?.length;
  const on = $derived(filters.filter(isOn).length);
  const shown = $derived(phone ? [...filters.filter(isOn), ...filters.filter((kind) => !isOn(kind))] : filters);

  /** One just turned on moves to the front, so the strip goes back there to show it. */
  let strip = $state<HTMLElement>();
  $effect(() => {
    if (phone && on && strip) strip.scrollLeft = 0;
  });
</script>

<div class="view-bar" class:phone role="group" aria-label="View">
  {#if views.length > 1}<SegmentedControl label="View" size="sm" options={views} value={view} onchange={onview} />{/if}
  <!-- Notes with no labels have nothing to filter by. -->
  {#if filters.length}
    <div class="filters" role="group" aria-label="Filters" bind:this={strip}>
      <span class="mark"><Icon name="filter" size="lg" /></span>
      {#each shown as kind (kind)}<FilterMenu {screen} {kind} {view} {phone} />{/each}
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

  .phone {
    flex-wrap: wrap;
    align-items: center;
    row-gap: 0;
  }

  /* The room above and below holds the buttons' taller touch areas, which
     would make the strip scroll up and down too. */
  .phone .filters {
    order: 1;
    flex: 1 0 100%;
    flex-wrap: nowrap;
    overflow-x: auto;
    padding-block: var(--mica-space-2);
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
