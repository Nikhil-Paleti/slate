<script lang="ts">
  // Edit space: its name, why it matters, Active or Someday,
  // its color and icon, and Close, Reopen or Delete. Everything else about it is
  // on its page.
  import { Button, Dialog, Select, Subhead, TextField } from 'mica';
  import { HABIT_ICONS } from '../lib/habits';
  import { STATE_NAMES, editSpace, setSpaceState } from '../lib/spaces';
  import type { Screen } from '../lib/screen.svelte';
  import { bringSpaceBack } from '../lib/topic-menus';
  import { INTEREST_STATES, type Space, type SpaceState } from '../lib/types';
  import IconSelect from './IconSelect.svelte';
  import OwnColor from './OwnColor.svelte';

  let { screen, space }: { screen: Screen; space: Space } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);

  function setState(state: SpaceState) {
    setSpaceState(replica, space, state);
  }

  /** Close and Delete ask first, in a dialog that says what goes along. */
  function ask(kind: 'close-space' | 'delete-space') {
    ui.editingSpace = false;
    ui.ask = { kind, id: space.id };
  }

  const STATE_OPTIONS = INTEREST_STATES.filter((s) => s !== 'archived').map((s) => ({ value: s, label: STATE_NAMES[s] }));
  /** The habit icons, then mica's ones for things he builds and plays. */
  const ICONS = [...HABIT_ICONS, 'cpu', 'server', 'cog', 'package', 'printer', 'camera', 'compass', 'paddle'];
</script>

<Dialog bind:open={() => ui.editingSpace, (v) => (ui.editingSpace = v)} title="Edit space" size="md" class="space-dialog">
  <div class="body">
    <TextField
      label="Name"
      value={space.name}
      onchange={(e: Event & { currentTarget: HTMLInputElement }) => {
        const n = e.currentTarget.value.trim();
        if (n) editSpace(replica, space, { name: n });
        else e.currentTarget.value = space.name;
      }}
      onkeydown={(e: KeyboardEvent & { currentTarget: HTMLInputElement }) => {
        if (e.key === 'Enter') e.currentTarget.blur();
      }}
    />
    <TextField
      label="Why it matters"
      value={space.why}
      placeholder="What you want out of it"
      onchange={(e: Event & { currentTarget: HTMLInputElement }) => editSpace(replica, space, { why: e.currentTarget.value })}
    />

    <!-- A closed one has Reopen below instead. -->
    {#if space.state !== 'archived'}
    <section class="group">
      <Select id="i-state" label="State" showLabel options={STATE_OPTIONS} value={space.state} onchange={setState} />
    </section>
    {/if}

    <section class="group">
      <Subhead title="Look" level={3} />
      <OwnColor
        value={space.color}
        none="None, so it’s in the theme from Settings. Pick one and the whole app is in it while this space is open."
        onchange={(color) => editSpace(replica, space, { color })}
      />
      <IconSelect
        id="i-icon"
        icons={ICONS}
        value={space.icon || 'target'}
        onchange={(icon) => editSpace(replica, space, { icon })}
      />
    </section>
  </div>
  {#snippet footer()}
    {#if space.state === 'archived'}
      <Button size="sm" onclick={() => bringSpaceBack(screen, space)}>Reopen</Button>
    {:else}
      <Button size="sm" onclick={() => ask('close-space')}>Close space</Button>
    {/if}
    <Button size="sm" variant="danger" onclick={() => ask('delete-space')}>Delete</Button>
    <Button size="sm" variant="primary" onclick={() => (ui.editingSpace = false)}>Done</Button>
  {/snippet}
</Dialog>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }
</style>
