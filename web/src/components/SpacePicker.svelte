<script lang="ts">
  // Picks one or more spaces, in order: the first is the main one, which
  // gives the color and gets the time. Each space is a row to tick, and a new
  // one can be named on the spot.
  import { Badge, Button, Checkbox, ListRow, TextField } from 'mica';
  import { createSpace, sortedSpaces } from '../lib/spaces';
  import type { Screen } from '../lib/screen.svelte';
  import type { Space } from '../lib/types';
  import SpaceIcon from './SpaceIcon.svelte';

  let {
    screen,
    value,
    locked = [],
    onchange,
  }: {
    screen: Screen;
    /** The spaces picked, the main one first. */
    value: readonly string[];
    /** Spaces it's in through its topic, which can't be unticked here. */
    locked?: readonly Space[];
    onchange: (spaces: string[]) => void;
  } = $props();
  const replica = $derived(screen.session.replica);
  const fixed = $derived(new Set(locked.map((a) => a.id)));
  const spaces = $derived(
    sortedSpaces(replica.spaces.values()).filter(
      (a) => a.state !== 'archived' || value.includes(a.id) || fixed.has(a.id),
    ),
  );
  /** The topic's first space leads when it brings any; else the first one picked. */
  const main = $derived(locked[0]?.id ?? value[0]);
  const several = $derived(locked.length + value.length > 1);
  let fresh = $state('');

  function toggle(id: string) {
    if (!fixed.has(id)) onchange(value.includes(id) ? value.filter((a) => a !== id) : [...value, id]);
  }

  function add() {
    const name = fresh.trim();
    if (!name) return;
    const same = spaces.find((a) => a.name.toLowerCase() === name.toLowerCase());
    const id = same?.id ?? createSpace(replica, replica.spaces.values(), name, '', true)?.id;
    fresh = '';
    if (id && !value.includes(id) && !fixed.has(id)) onchange([...value, id]);
  }
</script>

<div class="picker" role="group" aria-label="Spaces">
  {#if spaces.length}
    <ul>
      {#each spaces as space (space.id)}
        {@const on = fixed.has(space.id) || value.includes(space.id)}
        <ListRow size="sm" selected={on} current={false} onclick={() => toggle(space.id)}>
          {#snippet leading()}
            <Checkbox checked={on} disabled={fixed.has(space.id)} aria-label={space.name} onchange={() => toggle(space.id)} />
            <SpaceIcon {space} />
          {/snippet}
          {space.name}
          {#snippet end()}
            {#if fixed.has(space.id)}<Badge variant="outline" size="sm">From the topic</Badge>{/if}
            {#if several && space.id === main}
              <Badge variant="soft" size="sm">Main</Badge>
            {:else if on && !locked.length}
              <Button variant="ghost" size="sm" onclick={() => onchange([space.id, ...value.filter((a) => a !== space.id)])}>Make main</Button>
            {:else if space.state === 'someday' && !on}
              <Badge variant="outline" size="sm">Someday</Badge>
            {/if}
          {/snippet}
        </ListRow>
      {/each}
    </ul>
  {/if}
  <div class="new">
    <TextField
      label={spaces.length ? 'Or name a new space' : 'Name a space'}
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
    align-items: center;
    gap: var(--mica-space-2);
  }

  .new > :global(:first-child) {
    flex: 1;
  }
</style>
