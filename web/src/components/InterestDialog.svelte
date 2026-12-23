<script lang="ts">
  // Edit interest: its name, why it matters, Active or Someday,
  // its color and icon, and Close, Reopen or Delete. Everything else about it is
  // on its page.
  import { Button, Dialog, Select, Subhead, TextField } from 'mica';
  import { HABIT_ICONS } from '../lib/habits';
  import { STATE_NAMES, editInterest, setInterestState } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import { bringAreaBack } from '../lib/topic-menus';
  import { INTEREST_STATES, type Interest, type InterestState } from '../lib/types';
  import IconSelect from './IconSelect.svelte';
  import OwnColor from './OwnColor.svelte';

  let { screen, interest }: { screen: Screen; interest: Interest } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);

  function setState(state: InterestState) {
    setInterestState(replica, interest, state);
  }

  /** Close and Delete ask first, in a dialog that says what goes along. */
  function ask(kind: 'close-area' | 'delete-area') {
    ui.editingInterest = false;
    ui.ask = { kind, id: interest.id };
  }

  const STATE_OPTIONS = INTEREST_STATES.filter((s) => s !== 'archived').map((s) => ({ value: s, label: STATE_NAMES[s] }));
  /** The habit icons, then mica's ones for things he builds and plays. */
  const ICONS = [...HABIT_ICONS, 'cpu', 'server', 'cog', 'package', 'printer', 'camera', 'compass', 'paddle'];
</script>

<Dialog bind:open={() => ui.editingInterest, (v) => (ui.editingInterest = v)} title="Edit area" size="md" class="interest-dialog">
  <div class="body">
    <TextField
      label="Name"
      value={interest.name}
      onchange={(e: Event & { currentTarget: HTMLInputElement }) => {
        const n = e.currentTarget.value.trim();
        if (n) editInterest(replica, interest, { name: n });
        else e.currentTarget.value = interest.name;
      }}
      onkeydown={(e: KeyboardEvent & { currentTarget: HTMLInputElement }) => {
        if (e.key === 'Enter') e.currentTarget.blur();
      }}
    />
    <TextField
      label="Why it matters"
      value={interest.why}
      placeholder="What you want out of it"
      onchange={(e: Event & { currentTarget: HTMLInputElement }) => editInterest(replica, interest, { why: e.currentTarget.value })}
    />

    <!-- A closed one has Reopen below instead. -->
    {#if interest.state !== 'archived'}
    <section class="group">
      <Select id="i-state" label="State" showLabel options={STATE_OPTIONS} value={interest.state} onchange={setState} />
    </section>
    {/if}

    <section class="group">
      <Subhead title="Look" level={3} />
      <OwnColor
        value={interest.color}
        none="None, so it’s in the theme from Settings. Pick one and the whole app is in it while this area is open."
        onchange={(color) => editInterest(replica, interest, { color })}
      />
      <IconSelect
        id="i-icon"
        icons={ICONS}
        value={interest.icon || 'target'}
        onchange={(icon) => editInterest(replica, interest, { icon })}
      />
    </section>
  </div>
  {#snippet footer()}
    {#if interest.state === 'archived'}
      <Button size="sm" onclick={() => bringAreaBack(screen, interest)}>Reopen</Button>
    {:else}
      <Button size="sm" onclick={() => ask('close-area')}>Close area</Button>
    {/if}
    <Button size="sm" variant="danger" onclick={() => ask('delete-area')}>Delete</Button>
    <Button size="sm" variant="primary" onclick={() => (ui.editingInterest = false)}>Done</Button>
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
