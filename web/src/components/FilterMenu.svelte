<script lang="ts">
  // One filter in the bar: its name while it's off, what it's set to while
  // it's on, with an x to clear it. Its menu ticks as many values as he
  // likes, each with how many tasks it would show, and stays open for more.
  // On a phone the same list comes up from the bottom.
  import { Button, Checkbox, Icon, IconChip, Menu, Sheet, iconPath, type MenuItem } from 'mica';
  import '../lib/glyphs';
  import { FILTER_NAMES, NONE, toggled, withPicked, type FilterKind } from '../lib/filters';
  import { interestHue } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';

  let { screen, kind, phone = false }: { screen: Screen; kind: FilterKind; phone?: boolean } = $props();
  let open = $state(false);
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

  const toggle = (value: string) => screen.filter(toggled(screen.filters, kind, value));
  const clear = () => screen.filter(withPicked(screen.filters, kind, []));

  const items = $derived<MenuItem[]>(
    options.map((o) => ({
      label: o.name,
      hint: String(o.count),
      chip: tile(o.value),
      checked: o.picked,
      keepOpen: true,
      onselect: () => toggle(o.value),
    })),
  );
</script>

{#snippet button(props: object)}
  <Button {...props} size="sm" variant={picked.length ? 'secondary' : 'ghost'} label={picked.length ? `${name}: ${picked.join(', ')}` : undefined}>
    {value || name}
    {#if !picked.length}<Icon name="chevron-down" />{/if}
  </Button>
{/snippet}

{#if options.length}
  <span class="filter" data-filter={kind}>
    {#if phone}
      {@render button({ 'aria-haspopup': 'dialog', 'aria-expanded': open, onclick: () => (open = true) })}
      <Sheet bottom bind:open title={name}>
        <ul class="values">
          {#each options as o (o.value)}
            {@const chip = tile(o.value)}
            <li>
              <Checkbox checked={o.picked} onchange={() => toggle(o.value)}>
                {#if chip}<IconChip icon={chip.icon} color={chip.color} size="xs" />{/if}
                {o.name}
              </Checkbox>
              <span class="count">{o.count}</span>
            </li>
          {/each}
        </ul>
        {#snippet footer()}
          <Button variant="ghost" disabled={!picked.length} onclick={clear}>Clear</Button>
          <Button variant="primary" onclick={() => (open = false)}>Done</Button>
        {/snippet}
      </Sheet>
    {:else}
      <Menu label={name} {items}>
        {#snippet trigger(props)}{@render button(props as object)}{/snippet}
      </Menu>
    {/if}
    {#if picked.length}
      <Button size="sm" variant="ghost" label="Clear {name}" onclick={clear}>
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

  .values {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .values li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--mica-space-4);
  }

  .count {
    color: var(--mica-on-surface-variant);
  }
</style>
