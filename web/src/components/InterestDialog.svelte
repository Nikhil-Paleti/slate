<script lang="ts">
  // Edit interest: its name, why it matters, Active or Someday (with a
  // warning when its hours would go past a space's week), its hours a week in
  // each space, its color and icon, and Close, Reopen or Delete. Everything else
  // about it is on its page.
  import { Button, Dialog, DurationPicker, Field, Select, Subhead, TextField, ToggleGroup, formatDuration } from 'mica';
  import { COLOR_OPTIONS, HABIT_ICONS } from '../lib/habits';
  import { STATE_NAMES, budgetTotal, editInterest, interestHue, setBudget, setInterestState } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import { bringAreaBack } from '../lib/topic-menus';
  import { INTEREST_STATES, type Interest, type InterestState } from '../lib/types';
  import { overIfActive } from '../lib/week';

  let { screen, interest }: { screen: Screen; interest: Interest } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);

  /** A budget past what a week holds, by space id, until it's fixed. */
  let budgetErrors = $state<Record<string, string>>({});

  function setState(state: InterestState) {
    setInterestState(replica, interest, state);
  }

  /** The spaces it puts past his hours, active or if made active: a warning, never a stop. */
  const overruns = $derived(overIfActive(replica, interest, screen.day, screen.now.getTime()));
  const overText = $derived(
    overruns
      .map((o) => `${screen.spaces.find((s) => s.id === o.spaceId)?.name ?? 'A space'} ${formatDuration(o.over)} over your ${formatDuration(o.hours)}`)
      .join(' and '),
  );

  /** Close and Delete ask first, in a dialog that says what goes along. */
  function ask(kind: 'close-area' | 'delete-area') {
    ui.editingInterest = false;
    ui.ask = { kind, id: interest.id };
  }

  /** Active says what it adds to the weeks while it isn't. */
  const STATE_OPTIONS = $derived(
    INTEREST_STATES.filter((s) => s !== 'archived').map((s) => ({
      value: s,
      label: STATE_NAMES[s],
      hint: s === 'active' && interest.state !== 'active' && budgetTotal(interest) ? `+${formatDuration(budgetTotal(interest))} a week` : undefined,
    })),
  );
  /** The habit icons, then mica's ones for things he builds and plays. */
  const ICONS = [...HABIT_ICONS, 'cpu', 'server', 'cog', 'package', 'printer', 'camera', 'compass', 'paddle'];
  const ICON_ITEMS = ICONS.map((i) => ({ value: i, label: i[0]!.toUpperCase() + i.slice(1), icon: i }));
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
      {#if overText}
        <p class="over" role="note">
          {interest.state === 'active' ? `This week: ${overText}.` : `Starting it puts ${overText} this week.`}
        </p>
      {/if}
    </section>
    {/if}

    <section class="group">
      <Subhead title="Hours a week" level={3} />
      {#each screen.spaces as s (s.id)}
        <DurationPicker
          label="In {s.name}"
          size="sm"
          presets={[60, 120, 240, 480]}
          value={interest.budget?.[s.id]}
          dayMinutes={0}
          error={budgetErrors[s.id] || undefined}
          onchange={(v) => {
            const ok = setBudget(replica, interest, s.id, v ?? null);
            budgetErrors = { ...budgetErrors, [s.id]: ok ? '' : 'A week has 168 hours.' };
          }}
        />
      {/each}
      <p class="hint">While it's active, each space's week sets this much aside, less what its own tasks and habits already plan.</p>
    </section>

    <section class="group">
      <Subhead title="Look" level={3} />
      <Select
        id="i-color"
        label="Color"
        showLabel
        options={COLOR_OPTIONS}
        value={interestHue(interest)}
        onchange={(v) => editInterest(replica, interest, { color: v })}
      />
      <Field label="Icon" mode="group">
        {#snippet children()}
          <ToggleGroup
            label="Icon"
            items={ICON_ITEMS}
            iconOnly
            size="sm"
            value={interest.icon}
            onchange={(v) => editInterest(replica, interest, { icon: typeof v === 'string' ? v : '' })}
          />
        {/snippet}
      </Field>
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

  .over {
    margin: 0;
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-warn-text);
  }

  .hint {
    margin: 0;
    color: var(--mica-on-surface-variant);
    font-size: var(--mica-font-size-sm);
  }
</style>
