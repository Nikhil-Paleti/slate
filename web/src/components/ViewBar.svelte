<script lang="ts">
  // The bar under a page's title, the same on every page that lists tasks:
  // the view at the left, the filters after it, and what the rows are
  // grouped by at the end. Where there's no room for one line, the filters go
  // under the other two, with the whole width to themselves. What still
  // doesn't fit slides sideways, on a phone with the ones that are on first.
  import { Button, ChipSet, FilterChip, Icon, PriorityIcon, SegmentedControl, StatusIcon, type Option } from 'mica';
  import type { Snippet } from 'svelte';
  import { FILTER_NAMES, NONE, withPicked, type FilterKind } from '../lib/filters';
  import type { Screen } from '../lib/screen.svelte';
  import type { Priority, TaskStatus } from '../lib/types';
  import type { View } from '../lib/ui.svelte';
  import SpaceIcon from './SpaceIcon.svelte';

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
  /** Each filter with what it offers and how much each value would show. */
  const options = $derived(
    new Map(
      screen.filterKinds(view).map((kind) => [
        kind,
        screen.filterOptions(kind, view).map((o) => ({ value: o.value, label: o.name, hint: String(o.count) })),
      ]),
    ),
  );
  const filters = $derived([...options.keys()].filter((kind) => options.get(kind)!.length));
  const isOn = (kind: FilterKind) => !!screen.filters[kind]?.length;
  const on = $derived(filters.filter(isOn).length);
  const shown = $derived(phone ? [...filters.filter(isOn), ...filters.filter((kind) => !isOn(kind))] : filters);

  /** The filters whose values have an icon elsewhere in the app; their menus draw it too. */
  const icons = $derived<Partial<Record<FilterKind, Snippet<[Option<string>]>>>>({ status, priority, space });

  /** One just turned on moves to the front, so the strip goes back there to show it. */
  let strip = $state<HTMLDivElement | null>(null);
  $effect(() => {
    if (phone && on && strip) strip.scrollLeft = 0;
  });
</script>

{#snippet status(o: Option<string>)}
  {#if o.value === NONE}<Icon name="note" size="lg" />{:else}<StatusIcon status={o.value as TaskStatus} label="" />{/if}
{/snippet}
{#snippet priority(o: Option<string>)}<PriorityIcon priority={Number(o.value) as Priority} label="" />{/snippet}
{#snippet space(o: Option<string>)}
  {@const space = screen.session.replica.spaces.get(o.value)}
  {#if space}<SpaceIcon {space} />{/if}
{/snippet}

<div class="view-bar" role="group" aria-label="View">
  <div class="line">
    {#if views.length > 1}<SegmentedControl label="View" size="sm" options={views} value={view} onchange={onview} />{/if}
    <!-- Notes with no labels have nothing to filter by. -->
    {#if filters.length}
      <div class="filters">
        <ChipSet label="Filters" bind:ref={strip}>
          <span class="mark"><Icon name="filter" size="lg" /></span>
          {#each shown as kind (kind)}
            <FilterChip
              data-filter={kind}
              label={FILTER_NAMES[kind]}
              options={options.get(kind)!}
              icon={icons[kind]}
              value={[...(screen.filters[kind] ?? [])]}
              onchange={(picked) => screen.filter(withPicked(screen.filters, kind, picked))}
            />
          {/each}
        </ChipSet>
        <!-- Beside the chips, so it stays in sight when they slide. -->
        {#if on > 1}<Button size="sm" variant="ghost" onclick={() => screen.filter({})}>Clear all</Button>{/if}
      </div>
    {/if}
    {#if end}<div class="end">{@render end()}</div>{/if}
  </div>
</div>

<style>
  .view-bar {
    container-type: inline-size;
    padding-bottom: var(--mica-space-1);
  }

  .line {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2) var(--mica-space-4);
  }

  .filters {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--mica-space-2);
    min-width: 0;
  }

  .end {
    flex: none;
    margin-left: auto;
  }

  /* Four views, five filters and Group take about this much. */
  @container (width < 1000px) {
    .line {
      flex-wrap: wrap;
    }

    .filters {
      order: 1;
      flex: 1 0 100%;
    }
  }

  .mark {
    display: grid;
    flex: none;
    color: var(--mica-on-surface-variant);
  }
</style>
