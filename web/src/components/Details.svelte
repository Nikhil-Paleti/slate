<script lang="ts">
  // A task's or note's properties. Each edits in place and syncs as it changes.
  import { Badge, Button, Combobox, DateField, Field, Select, TimeField } from 'mica';
  import * as act from '../lib/actions';
  import { addLabelNamed } from '../lib/labels';
  import { titleOf } from '../lib/names';
  import { planSpan } from '../lib/plan';
  import type { Screen } from '../lib/screen.svelte';
  import { addedSpaces, removeSpace, topicSpaces } from '../lib/space-items';
  import { isNote, type Space, type Task } from '../lib/types';
  import { isClosed, today } from '../lib/view';
  import EstimateField from './EstimateField.svelte';
  import PriorityPick from './PriorityPick.svelte';
  import StatusPick from './StatusPick.svelte';

  let { screen, task }: { screen: Screen; task: Task } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);

  /** The new card, while these are its properties. */
  const fresh = $derived(screen.newCard?.id === task.id ? screen.newCard : null);
  const note = $derived(isNote(task));
  const topic = $derived(screen.topicOf(task));
  /** Open work has an estimate and a day, so they can be changed but not taken away. */
  const keepsPlan = $derived(!note && !isClosed(task));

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
  const theirs = $derived(topic ? topicSpaces(topic, replica) : []);
  const added = $derived(addedSpaces(task, replica));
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

  /** Takes it out of a space it was put in by hand. */
  function leave(space: Space) {
    const id = task.id;
    ui.say(`Took it out of ${space.name}`, replica.withUndo(() => removeSpace(replica, 'task', id, space.id)));
  }

  function pickLabel(id: string | null) {
    if (id) act.toggleLabel(replica, task, id);
    else ui.ask = { kind: 'labels' };
    labelPick = undefined;
  }
</script>

<div class="props">
  <Field label="Status" inline id="p-status">
    {#snippet children({ id })}
      <StatusPick {screen} {task} {id} />
    {/snippet}
  </Field>

  {#if !note || (fresh && task.priority)}
    <Field label="Priority" inline id="p-priority">
      {#snippet children({ id })}
        <PriorityPick {screen} {task} {id} />
      {/snippet}
    </Field>
  {/if}

  {#if !note || fresh}
    <Field label="Day" inline id="p-day">
      {#snippet children({ id })}
        <div class="when">
          <DateField
            {id}
            size="sm"
            label="Day"
            placeholder="Pick a day"
            weekStart={screen.weekStart}
            warnPast={!isClosed(task) && !lastDay}
            bind:value={() => task.do_on ?? undefined, (v) => setDay(v ?? null)}
          />
          <TimeField
            size="sm"
            label="At"
            value={task.do_at ?? undefined}
            onchange={(v) => {
              act.setDoAt(replica, task, v ?? null, today(screen.now));
              fresh?.planned();
            }}
          />
        </div>
      {/snippet}
    </Field>

    {#if task.do_on}
      <Field label="Last day" inline id="p-until">
        {#snippet children({ id })}
          <DateField
            {id}
            size="sm"
            label="Last day"
            placeholder="None"
            weekStart={screen.weekStart}
            min={task.do_on ?? undefined}
            warnPast={!isClosed(task)}
            bind:value={() => lastDay, (v) => act.setDoUntil(replica, task, v ?? null)}
          />
        {/snippet}
      </Field>
    {/if}

    <Field label="Estimate" inline id="p-estimate">
      {#snippet children({ id })}
        <EstimateField
          {id}
          placeholder="Add an estimate"
          clearable={!keepsPlan}
          value={task.estimate}
          onchange={(m) => {
            act.setEstimate(replica, task, m);
            fresh?.planned();
          }}
        />
      {/snippet}
    </Field>
  {/if}

  {#if !note || (fresh && task.due)}
    <Field label="Due date" inline id="p-due">
      {#snippet children({ id })}
        <DateField
          {id}
          size="sm"
          label="Due date"
          placeholder="None"
          weekStart={screen.weekStart}
          value={task.due ?? undefined}
          warnPast={!isClosed(task)}
          onchange={(v) => act.setDue(replica, task, v ?? null)}
        />
      {/snippet}
    </Field>
  {/if}

  <Field label="Topic" inline id="p-topic">
    {#snippet children({ id })}
      <Select
        {id}
        size="sm"
        label="Topic"
        searchable={topicOptions.length > 8}
        options={topicOptions}
        value={topic?.id ?? null}
        onchange={(v) => act.setTopic(replica, task, v)}
      />
    {/snippet}
  </Field>

  <Field
    label="Spaces"
    inline
    mode="group"
    class="spaces"
    description={theirs.length ? `The topic ${topic!.name} brings ${theirs.map((a) => a.name).join(' and ')}` : undefined}
  >
    {#snippet children()}
      {#each theirs as space (space.id)}
        <Badge size="sm" variant="outline">{space.name}</Badge>
      {/each}
      {#each added as space (space.id)}
        <Badge size="sm" variant="outline" removeLabel="Take out of {space.name}" onremove={() => leave(space)}>{space.name}</Badge>
      {/each}
      <Button variant="ghost" size="sm" onclick={chooseSpaces}>
        {theirs.length || added.length ? 'Change' : 'Choose spaces'}
      </Button>
    {/snippet}
  </Field>

  <Field label="Labels" inline mode="group" class="labels">
    {#snippet children()}
      {#each screen.labelsOf(task) as label (label.id)}
        <Badge
          size="sm"
          color={label.color || 'gray'}
          removeLabel="Remove {label.name}"
          onremove={() => act.toggleLabel(replica, task, label.id)}>{label.name}</Badge
        >
      {/each}
      <Combobox
        size="sm"
        label="Add label"
        placeholder="Add label"
        class="add-label"
        options={labelOptions}
        bind:value={labelPick}
        onchange={pickLabel}
        oncreate={(name) => addLabelNamed(replica, task, name)}
        labels={{ empty: 'No labels yet. Type a name to make one' }}
      />
    {/snippet}
  </Field>
</div>

{#if fresh}
  {#if fresh.beside && !fresh.made}<p class="about">It will be linked to {titleOf(fresh.beside)}.</p>{/if}
  {#if fresh.hint}<p class="about" role="status">{fresh.hint}</p>{/if}
{:else if note}
  <p class="about">This card is a note. Give it a status to make it a task, with an estimate and a day.</p>
{/if}

<style>
  /* The day and the time share a row, and the time drops under the day where the row is too narrow, as on a phone. */
  .when {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-2);
    min-width: 0;
  }

  .props {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  .about {
    margin: 0;
    padding: var(--mica-space-3);
    border-radius: var(--mica-shape-medium);
    background: var(--mica-surface-container);
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }

  /* As tall as the other rows' controls, so labels alone don't pull Due up under them. */
  .props :global(.labels .mica-field-control),
  .props :global(.spaces .mica-field-control) {
    min-height: var(--mica-control-md);
  }

  /* On a line of its own, its words start near where the spaces do. */
  .props :global(.spaces .mica-button) {
    margin-left: calc(-1 * var(--mica-space-2));
  }

  .props :global(.add-label) {
    width: 140px;
  }
</style>
