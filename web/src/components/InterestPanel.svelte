<script lang="ts">
  // An interest's panel: why it matters, Active, Someday or Archive (with a
  // swap when four are already active), the next task, how the weeks went,
  // and the projects, loose tasks and habits under it. Each of those opens
  // where it lives.
  import {
    Button,
    DurationPicker,
    Field,
    IconChip,
    iconPath,
    Kbd,
    ListRow,
    ProgressRing,
    Select,
    SidePanel,
    Sparkbars,
    Stat,
    StatusIcon,
    Subhead,
    TextField,
    ToggleGroup,
  } from 'mica';
  import { COLOR_OPTIONS, HABIT_ICONS, habitHue, scheduleText } from '../lib/habits';
  import {
    STATE_NAMES,
    editInterest,
    hoursText,
    budgetIn,
    interestHue,
    setBudget,
    setInterestState,
    swapActive,
  } from '../lib/interests';
  import { focusPanel } from '../lib/panel';
  import type { Screen } from '../lib/screen.svelte';
  import { ACTIVE_INTEREST_CAP, INTEREST_STATES, type Interest, type InterestState, type Task } from '../lib/types';
  import { projectColor } from '../lib/view';

  let { screen, interest }: { screen: Screen; interest: Interest } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);

  const f = $derived(screen.interestFacts.get(interest.id));
  const keys = $derived(
    screen.spaces
      .filter((s) => f?.spaces.includes(s.id))
      .map((s) => s.key)
      .join(', '),
  );
  const activeOthers = $derived(screen.interests.filter((i) => i.state === 'active' && i.id !== interest.id));
  let body: HTMLElement | undefined = $state();
  /** A budget past what a week holds, by space id, until it's fixed. */
  let budgetErrors = $state<Record<string, string>>({});
  /** The panel closes itself (Escape, the scrim, its close button); the interest goes once it has slid out. */
  let open = $state(true);
  /** Asked to make it active with four already active: pick one to send to Someday. */
  let swapping = $state(false);

  // The panel takes focus when it opens, and again on another interest (beside the list, only if it had it).
  $effect(() => {
    void interest.id;
    open = true;
    swapping = false;
    focusPanel(body);
  });

  function close() {
    ui.interest = null;
    ui.save();
  }

  function setState(state: InterestState) {
    swapping = !setInterestState(replica, replica.interests.values(), interest, state);
  }

  function swap(out: Interest) {
    swapActive(replica, out, interest);
    swapping = false;
  }

  function openTask(t: Task) {
    ui.open = t.id;
    ui.selected = t.id;
  }

  function remove() {
    const { id, name } = interest;
    replica.edit('interest', id, { deleted: true });
    close();
    ui.say(`Deleted ${name}`, () => replica.edit('interest', id, { deleted: false }));
  }

  // Escape in a field leaves the field; anywhere else the sheet closes on it.
  function onkeydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (e.key !== 'Escape' || !t.matches('input, textarea')) return;
    t.blur();
    e.stopPropagation();
    e.preventDefault();
  }

  const icon = $derived(interest.icon && iconPath(interest.icon) ? interest.icon : undefined);
  const STATE_OPTIONS = INTEREST_STATES.map((s) => ({ value: s, label: STATE_NAMES[s] }));
  /** The habit icons, then mica's ones for things he builds and plays. */
  const ICONS = [...HABIT_ICONS, 'cpu', 'server', 'cog', 'package', 'printer', 'camera', 'compass', 'paddle'];
  const ICON_ITEMS = ICONS.map((i) => ({ value: i, label: i[0]!.toUpperCase() + i.slice(1), icon: i }));
  const eightWeeks = $derived((f?.weeks ?? []).reduce((a, b) => a + b, 0));
</script>

{#snippet taskRow(t: Task)}
  <ListRow class="task" onclick={() => openTask(t)}>
    {#snippet leading()}<StatusIcon status={t.status} label="" size={16} />{/snippet}
    <span class="key">{screen.key(t)}</span>
    <span class="title">{t.title}</span>
  </ListRow>
{/snippet}

<SidePanel
  bind:open
  label={interest.name}
  width="var(--panel-width)"
  fullscreenBelow={760}
  padded={false}
  class="interest-panel"
  onclose={() => {
    if (ui.interest === interest.id) close();
  }}
>
  {#snippet header()}
    <IconChip {icon} color={interestHue(interest)} size="sm">
      {#if !icon}{interest.name.trim().slice(0, 1).toUpperCase()}{/if}
    </IconChip>
    <span class="where">Interest{keys ? ` · ${keys}` : ''}</span>
  {/snippet}
  {#snippet actions()}
    <span aria-hidden="true"><Kbd keys="esc" variant="outline" /></span>
  {/snippet}

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="body" bind:this={body} {onkeydown}>
    <TextField
      label="Name"
      size="lg"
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

    <section class="group">
      <Select id="i-state" label="State" showLabel options={STATE_OPTIONS} value={interest.state} onchange={setState} />
      {#if swapping}
        <div class="swap" role="group" aria-label="Interest to send to Someday">
          <p>
            {ACTIVE_INTEREST_CAP} of {ACTIVE_INTEREST_CAP} are active. Send one to Someday to start {interest.name}:
          </p>
          <div class="choices">
            {#each activeOthers as other (other.id)}
              <Button size="sm" onclick={() => swap(other)}>{other.name}</Button>
            {/each}
            <Button size="sm" variant="ghost" onclick={() => (swapping = false)}>Keep it in {STATE_NAMES[interest.state]}</Button>
          </div>
        </div>
      {/if}
    </section>

    <section class="group budget">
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

    {#if f?.next}
      <section class="group">
        <Subhead title="Next" level={3} />
        {@render taskRow(f.next)}
      </section>
    {/if}

    <section class="group">
      <div class="stats">
        <Stat label="This week" value={hoursText(f?.weekMs ?? 0)} />
        <Stat label="Last 8 weeks" value={hoursText(eightWeeks)} />
        <Sparkbars
          values={f?.weeks ?? []}
          limit={budgetIn(interest, screen.space ?? 'all')}
          label="Hours on {interest.name}, last 8 weeks"
          color={interestHue(interest)}
          format={hoursText}
        />
      </div>
      {#if f?.quietDays}<p class="quiet">Nothing in {f.quietDays} days</p>{/if}
    </section>

    <section class="group">
      <Subhead title="Projects" level={3} count={f?.projects.length ?? 0} />
      {#each f?.projects ?? [] as p (p.id)}
        {@const prog = screen.projectProgress.get(p.id) ?? { done: 0, total: 0 }}
        <ListRow class="project" onclick={() => ui.showProject(p.id)}>
          {#snippet leading()}
            <ProgressRing value={prog.done} max={prog.total} size={16} color={projectColor(p.id)} />
          {/snippet}
          <span class="title">{p.name}</span>
          {#snippet end()}<span class="nums">{prog.done}/{prog.total}</span>{/snippet}
        </ListRow>
      {:else}
        <p class="hint">No projects under it in this space.</p>
      {/each}
    </section>

    {#if f?.loose.length}
      <section class="group">
        <Subhead title="Tasks without a project" level={3} count={f.loose.length} />
        {#each f.loose as t (t.id)}{@render taskRow(t)}{/each}
      </section>
    {/if}

    {#if f?.habits.length}
      <section class="group">
        <Subhead title="Habits" level={3} count={f.habits.length} />
        {#each f.habits as h (h.id)}
          <ListRow
            class="habit"
            onclick={() => {
              ui.showHabits();
              ui.habit = h.id;
            }}
          >
            {#snippet leading()}
              <IconChip icon={h.icon && iconPath(h.icon) ? h.icon : undefined} color={habitHue(h)} size="sm">
                {#if !h.icon}{h.name.trim().slice(0, 1).toUpperCase()}{/if}
              </IconChip>
            {/snippet}
            <span class="title">{h.name}</span>
            {#snippet description()}{scheduleText(h)}{/snippet}
          </ListRow>
        {/each}
      </section>
    {/if}

    <TextField
      label="Notes"
      multiline
      placeholder="Links, what to try next"
      value={interest.notes}
      onchange={(e: Event & { currentTarget: HTMLTextAreaElement }) => editInterest(replica, interest, { notes: e.currentTarget.value })}
    />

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

    <div class="foot">
      <Button size="sm" onclick={() => setState(interest.state === 'archived' ? 'someday' : 'archived')}>
        {interest.state === 'archived' ? 'Bring back' : 'Archive'}
      </Button>
      <Button size="sm" variant="danger" onclick={remove}>Delete</Button>
    </div>
  </div>
</SidePanel>

<style>
  .where {
    font: var(--mica-type-small);
    color: var(--mica-text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .body {
    padding: var(--mica-space-4) var(--mica-space-5) var(--mica-space-6);
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  .swap {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
    padding: var(--mica-space-3);
    border-radius: var(--mica-radius-md);
    background: var(--mica-bg-subtle);
  }

  .swap p {
    margin: 0;
    font-size: var(--mica-font-size-sm);
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: var(--mica-space-2);
  }

  .stats {
    display: grid;
    grid-template-columns: 1fr 1fr auto;
    align-items: end;
    gap: var(--mica-space-3);
  }

  .key,
  .nums {
    color: var(--mica-text-3);
    font-family: var(--mica-font-mono);
    font-size: var(--mica-font-size-xs);
    margin-right: var(--mica-space-2);
  }

  .quiet {
    margin: 0;
    color: var(--mica-warn-text);
    font-size: var(--mica-font-size-sm);
  }

  .hint {
    margin: 0;
    color: var(--mica-text-3);
    font-size: var(--mica-font-size-sm);
  }

  .foot {
    display: flex;
    gap: var(--mica-space-2);
    justify-content: flex-end;
  }
</style>
