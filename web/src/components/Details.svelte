<script lang="ts">
  // A task's or note's properties, a row each: an icon and the value, which
  // edits in place and syncs as it changes. A row stays in its place while
  // it's empty, in gray. What only makes sense after another one (a time, a
  // last day and a repeat need a day, time spent an estimate) is offered in small words under that one.
  import { Badge, Combobox, DateField, Icon, ListGroup, ListRow, PriorityIcon, Select, StatusIcon, TimeField } from 'mica';
  import { tick } from 'svelte';
  import * as act from '../lib/actions';
  import { addLabelNamed } from '../lib/labels';
  import { titleOf } from '../lib/names';
  import type { AgentEdit } from '../lib/persist';
  import { planSpan } from '../lib/plan';
  import { relatedText, waitingText } from '../lib/relations';
  import type { Screen } from '../lib/screen.svelte';
  import { addedSpaces, topicSpaces } from '../lib/space-items';
  import { durationOf, formatLength } from '../lib/time';
  import { isNote, type Task } from '../lib/types';
  import { isClosed, today } from '../lib/view';
  import EstimateField from './EstimateField.svelte';
  import HistoryLine from './HistoryLine.svelte';
  import PriorityPick from './PriorityPick.svelte';
  import SpaceIcon from './SpaceIcon.svelte';
  import RepeatsRow from './RepeatsRow.svelte';
  import RowAction from './RowAction.svelte';
  import StatusPick from './StatusPick.svelte';
  import TimeTracker from './TimeTracker.svelte';

  let {
    screen,
    task,
    marks,
    phone = false,
  }: {
    screen: Screen;
    task: Task;
    /** What agents changed, for its history. */
    marks: AgentEdit[];
    /** In a phone's sheet, over the lists of what it's related to. */
    phone?: boolean;
  } = $props();

  /** mica's color for what a row hasn't got, made the theme's. */
  const ASKS = '--mica-on-surface-variant: var(--mica-primary)';
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);

  /** The new card, while these are its properties. */
  const fresh = $derived(screen.newCard?.id === task.id ? screen.newCard : null);
  const note = $derived(isNote(task));
  const topic = $derived(screen.topicOf(task));
  /** Open work has an estimate and a day, so they can be changed but not taken away. */
  const keepsPlan = $derived(!note && !isClosed(task));
  /** Work, and a new card that may become some. A note has no plan. */
  const plans = $derived(!note || !!fresh);
  /** A day and an estimate are asked for in the theme's color, not in gray. */
  const asks = $derived(keepsPlan || (note && !!fresh));

  /** Its last day, when it takes several: then it's late only after that one. */
  const lastDay = $derived.by(() => {
    const span = planSpan(task);
    return span && span.to > span.from ? span.to : undefined;
  });

  function setDay(day: string | null) {
    if (day === null && keepsPlan) return ui.say('A task needs a day. To drop the plan, set its status to No status.');
    act.setDoOn(replica, task, day);
    fresh?.planned();
  }

  /** A new card can go in a closed topic too, after the open ones. */
  const closedTopics = $derived(fresh ? screen.closedTopics : []);

  /** The spaces it's in through its topic, which only the topic changes, then the ones added by hand. */
  const spaces = $derived([...(topic ? topicSpaces(topic, replica) : []), ...addedSpaces(task, replica)]);
  const topicOptions = $derived([
    { value: null as string | null, label: 'None' },
    ...screen
      .topicsFor(task)
      .filter((p) => !closedTopics.includes(p))
      .map((p) => ({ value: p.id as string | null, label: p.name })),
    ...closedTopics.map((p) => ({ value: p.id as string | null, label: p.name, hint: 'Closed' })),
  ]);

  const labels = $derived(screen.labels);
  /** The labels it doesn't have, then the way to rename and delete them. */
  const labelOptions = $derived([
    ...labels.filter((l) => !task.labels.includes(l.id)).map((l) => ({ value: l.id as string | null, label: l.name })),
    ...(labels.length ? [{ value: null, label: 'Edit labels…', keywords: 'rename delete' }] : []),
  ]);
  let labelPick = $state<string | null | undefined>();

  function chooseSpaces() {
    // The box looks the card up.
    replica.makeHeld(task.id);
    ui.ask = { kind: 'task-spaces', id: task.id };
  }

  function pickLabel(id: string | null) {
    if (id) act.toggleLabel(replica, task, id);
    else ui.ask = { kind: 'labels' };
    labelPick = undefined;
  }

  let rows: HTMLElement | undefined = $state();
  /** What shows under the day though it's empty: just asked for, until it's set or left. */
  let adding = $state<'time' | 'until' | 'repeats' | null>(null);
  let untilOpen = $state(false);
  let repeatsOpen = $state(false);
  const showTime = $derived(!!task.do_on && (!!task.do_at || adding === 'time'));
  const showUntil = $derived(!!task.do_on && (!!lastDay || adding === 'until'));
  const showRepeats = $derived(!!task.repeats || (!!task.do_on && adding === 'repeats'));

  async function add(what: 'time' | 'until' | 'repeats') {
    adding = what;
    await tick();
    if (what === 'until') untilOpen = true;
    else if (what === 'repeats') repeatsOpen = true;
    else rows?.querySelector<HTMLElement>('.at [role="spinbutton"]')?.focus();
  }

  /** Hides one left empty. If the keys were on it, they go back to the words that offered it. */
  async function leave() {
    adding = null;
    await tick();
    // The page has them then, or the side bar.
    if (document.activeElement?.contains(rows ?? null)) rows?.querySelector<HTMLElement>('[data-row="day"] .mica-list-row-description button')?.focus();
  }

  const links = $derived(screen.linksOf(task));
  const related = $derived(links.some((l) => l.role === 'relates') ? relatedText(links) : null);
  const waiting = $derived(waitingText(links));

  /** To the lists under the text, where they open and change. */
  function toRelations() {
    const lists = rows?.closest('.body')?.querySelector<HTMLElement>('.relations');
    lists?.scrollIntoView({ block: 'nearest' });
    lists?.querySelector<HTMLElement>('.mica-row-open-text')?.focus();
  }

  const entries = $derived(screen.timeEntriesOf(task));
  const spent = $derived(entries.reduce((sum, e) => sum + durationOf(e), 0));
  const byAgents = $derived(entries.reduce((sum, e) => sum + (e.agent ? durationOf(e) : 0), 0));
  /** The time on it is unfolded, or unfolded to add the first of it. */
  let timeOpen = $state<'list' | 'add' | null>(null);
  const canSpend = $derived(!note && !fresh && !entries.length && !timeOpen && (!!task.estimate || isClosed(task)));

  async function addSpent() {
    timeOpen = 'add';
    await tick();
    rows?.querySelector<HTMLElement>('.spent form button')?.focus();
  }

  async function cancelSpent() {
    if (entries.length) return;
    timeOpen = null;
    await tick();
    rows?.querySelector<HTMLElement>('[data-row="estimate"] .mica-list-row-description button')?.focus();
  }
</script>

<div class="rows" bind:this={rows}>
  <ListGroup aria-label="Status and plan">
    <ListRow size="sm" data-row="status">
      {#snippet leading()}{#if task.status}<StatusIcon status={task.status} label="" />{:else}<Icon name="note" />{/if}{/snippet}
      <StatusPick {screen} {task} id="p-status" quiet />
    </ListRow>

    {#if plans}
      <ListRow size="sm" data-row="day" style={asks && !task.do_on ? ASKS : undefined} description={task.do_on && !isClosed(task) && !(showTime && showUntil && showRepeats) ? dayActions : undefined}>
        {#snippet leading()}<Icon name="calendar" />{/snippet}
        <DateField
          quiet
          id="p-day"
          size="sm"
          label="Day"
          placeholder={asks ? 'Pick a day' : 'No day'}
          weekStart={screen.weekStart}
          warnPast={!isClosed(task) && !lastDay}
          bind:value={() => task.do_on ?? undefined, (v) => setDay(v ?? null)}
        />
        {#if showUntil}
          <span class="word">to</span>
          <DateField
            quiet
            id="p-until"
            size="sm"
            label="Last day"
            placeholder="Last day"
            weekStart={screen.weekStart}
            min={task.do_on ?? undefined}
            warnPast={!isClosed(task)}
            bind:open={() => untilOpen, (open) => {
              untilOpen = open;
              if (!open && adding === 'until') void leave();
            }}
            bind:value={() => lastDay, (v) => act.setDoUntil(replica, task, v ?? null)}
          />
        {/if}
        {#if showTime}
          <TimeField
            quiet
            size="sm"
            label="At"
            class="at"
            value={task.do_at ?? undefined}
            onchange={(v) => {
              act.setDoAt(replica, task, v ?? null, today(screen.now));
              fresh?.planned();
            }}
            onfocusin={() => (adding = 'time')}
            onfocusout={(e: FocusEvent & { currentTarget: HTMLElement }) => {
              if (!e.currentTarget.contains(e.relatedTarget as Node | null)) adding = null;
            }}
          />
        {/if}
      </ListRow>

      {#if showRepeats}
        <RepeatsRow
          {screen}
          {task}
          bind:open={() => repeatsOpen, (open) => {
            repeatsOpen = open;
            if (!open && adding === 'repeats') void leave();
          }}
          onset={() => fresh?.planned()}
        />
      {/if}

      <ListRow size="sm" data-row="estimate" style={asks && !task.estimate ? ASKS : undefined} description={canSpend ? spentAction : undefined}>
        {#snippet leading()}<Icon name="hourglass" />{/snippet}
        <EstimateField
          quiet
          id="p-estimate"
          placeholder={asks ? 'Add an estimate' : 'No estimate'}
          clearable={!keepsPlan}
          value={task.estimate}
          onchange={(m) => {
            act.setEstimate(replica, task, m);
            fresh?.planned();
          }}
        />
        {#if task.estimate}<span class="word">estimate</span>{/if}
      </ListRow>
    {/if}

    {#if !note && (entries.length || timeOpen)}
      <ListRow size="sm" data-row="spent" trigger={{ 'aria-expanded': !!timeOpen, onclick: () => (timeOpen = timeOpen ? null : 'list') }}>
        {#snippet leading()}<Icon name="timer" />{/snippet}
        {spent ? `${formatLength(spent)} spent` : 'Time spent'}{#if byAgents}<span class="word">{` · ${formatLength(byAgents)} by agents`}</span>{/if}
        {#snippet end()}<Icon name={timeOpen ? 'chevron-up' : 'chevron-down'} />{/snippet}
      </ListRow>
      {#if timeOpen}
        <li class="spent">
          <TimeTracker {screen} {task} adding={timeOpen === 'add'} oncancel={cancelSpent} />
        </li>
      {/if}
    {/if}
  </ListGroup>

  <ListGroup aria-label="Topic and spaces">
    <ListRow size="sm" data-row="topic">
      {#snippet leading()}<Icon name="projects" />{/snippet}
      <Select
        quiet
        id="p-topic"
        size="sm"
        label="Topic"
        placeholder="Add topic"
        searchable={topicOptions.length > 8}
        options={topicOptions}
        value={topic?.id}
        onchange={(v) => act.setTopic(replica, task, v ?? null)}
      />
    </ListRow>
    <ListRow
      size="sm"
      data-row="spaces"
      muted={!spaces.length}
      trigger={{ onclick: chooseSpaces, 'aria-haspopup': 'dialog', 'aria-label': `Spaces: ${spaces.map((s) => s.name).join(', ') || 'none'}` }}
    >
      {#snippet leading()}{#if spaces[0]}<SpaceIcon space={spaces[0]} />{:else}<Icon name="target" />{/if}{/snippet}
      {spaces.map((s) => s.name).join(', ') || 'Add space'}
    </ListRow>
  </ListGroup>

  <ListGroup aria-label="Priority, due date and labels">
    {#if plans}
      <ListRow size="sm" data-row="priority">
        {#snippet leading()}<PriorityIcon priority={task.priority} />{/snippet}
        <PriorityPick {screen} {task} id="p-priority" quiet />
      </ListRow>
      <ListRow size="sm" data-row="due">
        {#snippet leading()}<Icon name="flag" />{/snippet}
        {#if task.due}<span class="word">Due</span>{/if}
        <DateField
          quiet
          id="p-due"
          size="sm"
          label="Due date"
          placeholder="Add due date"
          weekStart={screen.weekStart}
          value={task.due ?? undefined}
          warnPast={!isClosed(task)}
          onchange={(v) => act.setDue(replica, task, v ?? null)}
        />
      </ListRow>
    {/if}
    <ListRow size="sm" data-row="labels">
      {#snippet leading()}<Icon name="tag" />{/snippet}
      {#each screen.labelsOf(task) as label (label.id)}
        <Badge
          size="sm"
          color={label.color || 'gray'}
          removeLabel="Remove {label.name}"
          onremove={() => act.toggleLabel(replica, task, label.id)}>{label.name}</Badge
        >
      {/each}
      <Combobox
        quiet
        size="sm"
        label="Add label"
        placeholder={task.labels.length ? 'Add' : 'Add labels'}
        options={labelOptions}
        bind:value={labelPick}
        onchange={pickLabel}
        oncreate={(name) => addLabelNamed(replica, task, name)}
        labels={{ empty: 'No labels yet. Type a name to make one' }}
      />
    </ListRow>
    {#if links.length && !phone}
      <ListRow size="sm" data-row="relations" onclick={toRelations} description={related && waiting ? waits : undefined}>
        {#snippet leading()}<Icon name="link" />{/snippet}
        {related ?? waiting ?? 'Connected to finished work'}
      </ListRow>
    {/if}
  </ListGroup>

  {#if fresh}
    {#if fresh.beside && !fresh.made}<p class="hint">It will be linked to {titleOf(fresh.beside)}.</p>{/if}
    {#if fresh.hint}<p class="hint" role="status">{fresh.hint}</p>{/if}
  {:else}
    {#if note}<p class="hint">Give it a status to make it a task.</p>{/if}
    <HistoryLine {screen} {task} {marks} />
  {/if}
</div>

{#snippet dayActions()}
  {#if !showTime}<RowAction onclick={() => add('time')}>Add time</RowAction>{/if}
  {#if !showUntil}<RowAction onclick={() => add('until')}>Add last day</RowAction>{/if}
  {#if !showRepeats}<RowAction onclick={() => add('repeats')}>Repeat</RowAction>{/if}
{/snippet}

{#snippet waits()}{waiting}{/snippet}

{#snippet spentAction()}
  <RowAction onclick={addSpent}>Add time spent</RowAction>
{/snippet}

<style>
  .rows {
    /* They sit right on the page, with no fill of their own. */
    --mica-list-item-container: transparent;
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  .rows :global(.mica-list-row) {
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }

  .rows :global(.mica-list-row.history) {
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
  }

  /* A press on the row goes to its field, so a label's own button is over that. */
  .rows :global([data-row='labels'] .mica-badge) {
    position: relative;
    z-index: 1;
  }

  .spent {
    padding: var(--mica-space-2) var(--mica-space-3) var(--mica-space-3);
  }

  /* Its rows reach the sides, so their words line up with the form's. */
  .spent :global(.entries) {
    margin-inline: calc(-1 * var(--mica-space-4));
  }

  .word {
    color: var(--mica-on-surface-variant);
  }

  .hint {
    margin: 0;
    padding: 0 var(--mica-space-3);
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
  }
</style>
