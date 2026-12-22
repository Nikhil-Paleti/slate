<script lang="ts">
  // One filter in the bar: its name while it's off, what it's set to while
  // it's on, with an x to clear it. Its menu ticks as many values as he
  // likes, each with how many tasks it would show, and stays open for more.
  import { Button, Icon, Menu, iconPath, type MenuItem } from 'mica';
  import '../lib/glyphs';
  import { FILTER_NAMES, NONE, toggled, withPicked, type FilterKind } from '../lib/filters';
  import { interestHue } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';

  let { screen, kind }: { screen: Screen; kind: FilterKind } = $props();
  const name = $derived(FILTER_NAMES[kind]);
  const options = $derived(screen.filterOptions(kind));
  const picked = $derived(options.filter((o) => o.picked).map((o) => o.name));
  /** Two names fit; past that, how many. */
  const value = $derived(picked.length > 2 ? `${name}: ${picked.length}` : picked.join(', '));

  /** An area wears its own icon and color, as everywhere else. */
  function tile(id: string) {
    const area = kind === 'area' && id !== NONE ? screen.session.replica.interests.get(id) : undefined;
    return area ? { icon: area.icon && iconPath(area.icon) ? area.icon : 'target', color: interestHue(area) } : undefined;
  }

  const items = $derived<MenuItem[]>(
    options.map((o) => ({
      label: o.name,
      hint: String(o.count),
      chip: tile(o.value),
      checked: o.picked,
      keepOpen: true,
      onselect: () => screen.filter(toggled(screen.filters, kind, o.value)),
    })),
  );
</script>

{#if options.length}
  <span class="filter" data-filter={kind}>
    <Menu label={name} {items}>
      {#snippet trigger(props)}
        <Button {...props as object} size="sm" variant={picked.length ? 'secondary' : 'ghost'} label={picked.length ? `${name}: ${picked.join(', ')}` : undefined}>
          {value || name}
          {#if !picked.length}<Icon name="chevron-down" />{/if}
        </Button>
      {/snippet}
    </Menu>
    {#if picked.length}
      <Button size="sm" variant="ghost" label="Clear {name}" onclick={() => screen.filter(withPicked(screen.filters, kind, []))}>
        {#snippet icon()}<Icon name="close" />{/snippet}
      </Button>
    {/if}
  </span>
{/if}

<style>
  .filter {
    display: inline-flex;
    flex: none;
    align-items: center;
  }
</style>
