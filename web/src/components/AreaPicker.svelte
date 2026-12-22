<script lang="ts">
  // Picks one or more areas, in order: the first is the main one, which
  // gives the color and gets the time. Each area is a row to tick, and a new
  // one can be named on the spot.
  import { Badge, Button, Checkbox, ListRow, TextField } from 'mica';
  import { createInterest, sortedInterests } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import type { Interest } from '../lib/types';
  import AreaIcon from './AreaIcon.svelte';

  let {
    screen,
    value,
    locked = [],
    onchange,
  }: {
    screen: Screen;
    /** The areas picked, the main one first. */
    value: readonly string[];
    /** Areas it's in through its topic, which can't be unticked here. */
    locked?: readonly Interest[];
    onchange: (areas: string[]) => void;
  } = $props();
  const replica = $derived(screen.session.replica);
  const fixed = $derived(new Set(locked.map((a) => a.id)));
  const areas = $derived(
    sortedInterests(replica.interests.values()).filter(
      (a) => a.state !== 'archived' || value.includes(a.id) || fixed.has(a.id),
    ),
  );
  /** The topic's first area leads when it brings any; else the first one picked. */
  const main = $derived(locked[0]?.id ?? value[0]);
  const several = $derived(locked.length + value.length > 1);
  let fresh = $state('');

  function toggle(id: string) {
    if (!fixed.has(id)) onchange(value.includes(id) ? value.filter((a) => a !== id) : [...value, id]);
  }

  function add() {
    const name = fresh.trim();
    if (!name) return;
    const same = areas.find((a) => a.name.toLowerCase() === name.toLowerCase());
    const id = same?.id ?? createInterest(replica, replica.interests.values(), name, '', true)?.id;
    fresh = '';
    if (id && !value.includes(id) && !fixed.has(id)) onchange([...value, id]);
  }
</script>

<div class="picker" role="group" aria-label="Areas">
  {#if areas.length}
    <ul>
      {#each areas as area (area.id)}
        {@const on = fixed.has(area.id) || value.includes(area.id)}
        <ListRow size="sm" selected={on} current={false} onclick={() => toggle(area.id)}>
          {#snippet leading()}
            <Checkbox checked={on} disabled={fixed.has(area.id)} aria-label={area.name} onchange={() => toggle(area.id)} />
            <AreaIcon {area} />
          {/snippet}
          {area.name}
          {#snippet end()}
            {#if fixed.has(area.id)}<Badge variant="outline" size="sm">From the topic</Badge>{/if}
            {#if several && area.id === main}
              <Badge variant="soft" size="sm">Main</Badge>
            {:else if on && !locked.length}
              <Button variant="ghost" size="sm" onclick={() => onchange([area.id, ...value.filter((a) => a !== area.id)])}>Make main</Button>
            {:else if area.state === 'someday' && !on}
              <Badge variant="outline" size="sm">Someday</Badge>
            {/if}
          {/snippet}
        </ListRow>
      {/each}
    </ul>
  {/if}
  <div class="new">
    <TextField
      label={areas.length ? 'Or name a new area' : 'Name an area'}
      placeholder="Garden"
      bind:value={fresh}
      onkeydown={(e: KeyboardEvent) => {
        if (e.key !== 'Enter' || !fresh.trim()) return;
        e.preventDefault();
        add();
      }}
    />
    <Button disabled={!fresh.trim()} onclick={add}>Add</Button>
  </div>
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .new {
    display: flex;
    align-items: flex-end;
    gap: var(--mica-space-2);
  }

  .new > :global(:first-child) {
    flex: 1;
  }
</style>
