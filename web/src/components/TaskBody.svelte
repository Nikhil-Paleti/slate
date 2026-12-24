<script lang="ts">
  // A task or note itself: its title and description, its properties, and
  // what hangs off it (checklist, relations, time, subtasks, history). In the
  // side bar it is one column. As a page the text has a column of its own
  // and the rest sits in a pane beside it, or under it where there's no
  // room. The title and description come first either way.
  // Every property edits in place and syncs as it changes.
  import { Badge, Button, Card, Checkbox, Combobox, DateField, Field, Icon, ListGroup, ListRow, ParentLine, PriorityIcon, ProgressCount, RelativeTime, Select, Sheet, StatusIcon, TextField, TimeField } from 'mica';
  import { tick, untrack } from 'svelte';
  import * as act from '../lib/actions';
  import { reopenHome } from '../lib/closing';
  import { agentHistory } from '../lib/agent-history';
  import type { AgentChanges } from '../lib/api';
  import { addedSpaces, removeSpace, topicSpaces } from '../lib/space-items';
  import type { Screen } from '../lib/screen.svelte';
  import { PARENT_WORDS, PLAIN_WORDS, titleOf } from '../lib/names';
  import { planSpan } from '../lib/plan';
  import { blockedText } from '../lib/relations';
  import { changeStatus, planning } from '../lib/planning.svelte';
  import { isNote, TASK_STATUSES, type Space, type Task, type TaskStatus } from '../lib/types';
  import {
    PRIORITY_NAMES,
    PRIORITY_ORDER,
    STATUS_NAMES,
    agentEditText,
    isClosed,
    oneLine,
    today,
  } from '../lib/view';
  import Checklist from './Checklist.svelte';
  import Relations from './Relations.svelte';
  import EstimateField from './EstimateField.svelte';
  import PageText from './PageText.svelte';
  import PlanBox from './PlanBox.svelte';
  import TimeTracker from './TimeTracker.svelte';

  let {
    screen,
    task,
    page = false,
    phone = false,
    ref = $bindable(),
  }: {
    screen: Screen;
    task: Task;
    /** Laid out as a page: the text, with the details in a pane beside it. */
    page?: boolean;
    /** A page on a phone: the details wait in a sheet at the bottom. */
    phone?: boolean;
    /** The element all of it sits in. */
    ref?: HTMLElement;
  } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);

  /** The new card, while this is its page: its title fills in its fields, and a note shows what makes it a task. */
  const fresh = $derived(screen.newCard?.id === task.id ? screen.newCard : null);
  const topic = $derived(screen.topicOf(task));
  const parent = $derived(task.parent_id ? replica.tasks.get(task.parent_id) : undefined);
  const children = $derived(screen.childrenOf(task));
  const progress = $derived(screen.progressOf(task));
  /** What's in its way, named under its title. */
  const blockers = $derived(screen.blockersOf(task));
  /** The server's list of what agents changed here, once it has come. */
  let agentList = $state.raw<{ task: string; list: AgentChanges } | null>(null);
  const offline = $derived(screen.session.sync.connection === 'offline');
  $effect(() => {
    // Asked for as the task opens, and again shortly after it changes or the server is back.
    const id = task.id;
    // Agents change nothing on a card that isn't made yet.
    if (!task.created) return;
    void task.updated;
    void offline;
    let over = false;
    const again = untrack(() => agentList?.task === id);
    const wait = setTimeout(
      async () => {
        const list = await screen.session.agentChanges(id);
        if (list && !over) agentList = { task: id, list };
      },
      again ? 500 : 0,
    );
    return () => {
      over = true;
      clearTimeout(wait);
    };
  });
  const marks = $derived(
    agentHistory(task, agentList?.task === task.id ? agentList.list : null, screen.marks.get(task.id) ?? [], replica),
  );
  const labels = $derived(screen.labels);
  const unusedLabels = $derived(
    labels.filter((l) => !task.labels.includes(l.id)).map((l) => ({ value: l.id, label: l.name })),
  );

  const note = $derived(isNote(task));
  /** No status makes it a note, which a subtask can't be. */
  const statusOptions = $derived([
    ...TASK_STATUSES.map((s) => ({ value: s as TaskStatus | null, label: STATUS_NAMES[s] })),
    ...(task.parent_id ? [] : [{ value: null, label: 'No status', hint: 'Note' }]),
  ]);
  /** Counts picks that didn't take: the list is made again after one, or it would keep the pick and not take it twice. */
  let untaken = $state(0);
  function pickStatus(status: TaskStatus | null) {
    replica.makeHeld(task.id);
    if (!changeStatus(screen, task, status)) untaken++;
  }
  // The box that asks for a plan gives focus back to the status it was picked on.
  $effect(() => {
    if (planning.asked?.id !== task.id) return;
    return () =>
      void tick().then(() => {
        if (document.activeElement === document.body) ref?.querySelector<HTMLElement>('#p-status')?.focus();
      });
  });
  const priorityOptions = PRIORITY_ORDER.map((p) => ({ value: p, label: PRIORITY_NAMES[p] }));
  /** Open work has an estimate and a day, so they can be changed but not taken away. A subtask is part of its parent's plan. */
  const keepsPlan = $derived(!note && !task.parent_id && !isClosed(task));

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

  let detailsOpen = $state(false);
  let newChild = $state('');
  let labelPick = $state<string | undefined>();

  /** `id` because the last of it can be saved as another task takes its place. */
  function saveDescription(text: string, id: string) {
    const it = task.id === id ? task : replica.tasks.get(id);
    if (it) act.describe(replica, it, text);
  }

  function addChild(e: SubmitEvent) {
    e.preventDefault();
    const id = act.addSubtask(replica, task, newChild);
    if (!id) return;
    newChild = '';
    const { names, undo } = reopenHome(replica, replica.tasks.get(id)!);
    if (names.length) ui.say(`Reopened ${names.join(' and ')}`, undo);
  }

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

  function addLabel(id: string) {
    act.toggleLabel(replica, task, id);
    labelPick = undefined;
  }

  // Escape in a field leaves the field; anywhere else is for what shows the task.
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      const t = e.target as HTMLElement;
      if (!t.matches('input, textarea')) return;
      t.blur();
      e.stopPropagation();
      e.preventDefault();
    }
  }
</script>

{#snippet statusPick(id: string)}
  {#key untaken}
    <Select
      {id}
      size="sm"
      label="Status"
      options={statusOptions}
      value={task.status}
      onchange={pickStatus}
    >
      {#snippet icon(o)}{#if o.value}<StatusIcon status={o.value} label="" />{:else}<Icon name="note" size="lg" />{/if}{/snippet}
    </Select>
  {/key}
{/snippet}

{#snippet priorityPick(id: string)}
  <Select
    {id}
    size="sm"
    label="Priority"
    options={priorityOptions}
    value={task.priority}
    onchange={(v) => act.setPriority(replica, task, v)}
  >
    {#snippet icon(o)}<PriorityIcon priority={o.value} />{/snippet}
  </Select>
{/snippet}

<!-- What it is: its parent, title and description. -->
{#snippet words()}
  {#if parent}
    <ParentLine tag="" labels={PARENT_WORDS} title={titleOf(parent)} onclick={() => (ui.open = parent.id)} />
  {/if}

  <!-- Text until he's on it. It grows with a long title; Enter finishes it, and a pasted line break becomes a space. -->
  <div class="title">
    {#if fresh}
      <!-- svelte-ignore a11y_autofocus -->
      <TextField
        quiet
        multiline
        grow
        autofocus
        label="Title"
        hideLabel
        placeholder="What is it?"
        autocomplete="off"
        spellcheck="false"
        bind:value={() => fresh.title, (text) => fresh.type(text)}
        highlight={fresh.marks}
        onblur={() => fresh.settle()}
        onkeydown={(e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) => {
          // Enter is done with the title, and a habit is all in its title. Escape in an empty one leaves.
          const done = e.key === 'Enter' && !e.isComposing;
          if (!done && !(e.key === 'Escape' && !fresh.title)) return;
          e.preventDefault();
          e.stopPropagation();
          if (done && fresh.kind !== 'habit') e.currentTarget.blur();
          else ui.back();
        }}
      />
    {:else}
      <TextField
        quiet
        multiline
        grow
        label="Title"
        hideLabel
        value={task.title}
        onchange={(e: Event & { currentTarget: HTMLTextAreaElement }) => act.rename(replica, task, oneLine(e.currentTarget.value))}
        onkeydown={(e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            e.currentTarget.blur();
          }
        }}
      />
    {/if}
  </div>

  {#if blockers.length}
    <ParentLine tag="" labels={PLAIN_WORDS} title={blockedText(blockers)!} maxWidth={480} onclick={() => (ui.open = blockers[0]!.id)} />
  {/if}

  {#if phone && fresh?.kind !== 'habit'}
    <div class="quick">
      {@render statusPick('q-status')}
      {#if !note}{@render priorityPick('q-priority')}{/if}
      <Button onclick={() => (detailsOpen = true)}>Details</Button>
    </div>
  {/if}

  <div class="description">
    {#key task.id}
      <PageText
        of={task.id}
        text={task.description}
        onsave={saveDescription}
        placeholder={note ? 'Write your note…' : 'Add a description…'}
        label={note ? 'Note' : 'Description'}
        large={page}
      />
    {/key}
  </div>
{/snippet}

<!-- Its properties. -->
{#snippet details()}
  <div class="props">
    <Field label="Status" inline id="p-status">
      {#snippet children({ id })}
        {@render statusPick(id)}
      {/snippet}
    </Field>

    {#if !note || (fresh && task.priority)}
      <Field label="Priority" inline id="p-priority">
        {#snippet children({ id })}
          {@render priorityPick(id)}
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
              placeholder={task.parent_id ? 'With its parent' : 'Pick a day'}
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
        {#if unusedLabels.length}
          <Combobox
            size="sm"
            label="Add label"
            placeholder="Add label"
            class="add-label"
            options={unusedLabels}
            bind:value={labelPick}
            onchange={addLabel}
          />
        {:else if !labels.length}
          <span class="none">No labels yet</span>
        {/if}
      {/snippet}
    </Field>
  </div>

  {#if fresh}
    {#if fresh.beside && !fresh.made}<p class="about">It will be linked to {titleOf(fresh.beside)}.</p>{/if}
    {#if fresh.hint}<p class="about" role="status">{fresh.hint}</p>{/if}
  {:else if note}
    <p class="about">This card is a note. Give it a status to make it a task, with an estimate and a day.</p>
  {/if}
{/snippet}

<!-- The time on it. -->
{#snippet spent()}
  {#if !note}
    <TimeTracker {screen} {task} />
  {/if}
{/snippet}

{#snippet subtasks()}
  {#if !task.parent_id && !note}
    <div class="subs">
      <ListGroup title="Subtasks" collapsible={false}>
        {#snippet actions()}
          {#if progress}
            <ProgressCount format="long" value={progress.done} max={progress.total} label="Subtasks of {titleOf(task)}" />
          {/if}
        {/snippet}
        {#each children as kid (kid.id)}
          <ListRow muted={isClosed(kid)} onclick={() => (ui.open = kid.id)}>
            {#snippet leading()}
              <Checkbox
                shape="round"
                aria-label={kid.title}
                checked={kid.status === 'done'}
                onchange={() => act.setStatus(replica, kid, kid.status === 'done' ? 'todo' : 'done')}
              />
            {/snippet}
            {kid.title}
          </ListRow>
        {/each}
      </ListGroup>
      <form onsubmit={addChild}>
        <TextField size="sm" label="New subtask" hideLabel placeholder="Add a subtask" bind:value={newChild} />
      </form>
    </div>
  {/if}
{/snippet}

{#snippet history()}
  <ListGroup title="History" collapsible={false}>
    {#each marks as m (m.key)}
      <ListRow size="sm">
        {#snippet leading()}<Icon name="bot" size="lg" />{/snippet}
        {agentEditText(m)}
        {#snippet description()}{m.agent} · <RelativeTime value={m.at} />{#if m.settled === 'undone'} · undone{/if}{/snippet}
        {#snippet end()}
          {#if !m.settled}
            <Button variant="ghost" size="sm" onclick={() => replica.undoAgentEdit(m)}>Undo</Button>
          {/if}
        {/snippet}
      </ListRow>
    {/each}
    {#if task.updated > task.created}
      <ListRow size="sm">Last changed <RelativeTime value={task.updated} /></ListRow>
    {/if}
    <ListRow size="sm">Created {new Date(task.created).toLocaleDateString()}</ListRow>
  </ListGroup>
{/snippet}

<!-- What sits beside a page's text, or in a phone's sheet. -->
{#snippet aside()}
  <div class="column">
    {#if fresh?.kind === 'habit'}
      <p class="about" role="status">{fresh.hint}</p>
    {:else}
      {@render details()}
      {@render spent()}
      {#if !fresh}{@render history()}{/if}
    {/if}
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="body" class:page bind:this={ref} {onkeydown}>
  {#if page}
    <!-- Focused as the page opens, unless its title is, so Space, Page Down and the arrows scroll it at once: autofocus is where mica's page motion puts focus. -->
    <div {@attach fresh ? undefined : (el) => el.setAttribute('autofocus', '')} class="text" role="group" aria-label={titleOf(task)} tabindex="-1">
      <div class="column">
        {@render words()}
        {#if fresh?.kind !== 'habit'}
          <Checklist {screen} {task} />
          <Relations {screen} {task} />
        {/if}
        {@render subtasks()}
      </div>
    </div>
    {#if phone}
      <Sheet
        bottom
        bind:open={detailsOpen}
        title="Details"
        onkeydown={(e: KeyboardEvent) => {
          // Only the sheet closes, not the task under it.
          if (e.key !== 'Escape' || e.defaultPrevented) return;
          detailsOpen = false;
          e.preventDefault();
        }}
      >
        {@render aside()}
      </Sheet>
    {:else}
      <Card class="details" role="complementary" aria-label="Details">{@render aside()}</Card>
    {/if}
  {:else}
    {@render words()}
    {@render details()}
    <Checklist {screen} {task} />
    <Relations {screen} {task} />
    {@render spent()}
    {@render subtasks()}
    {@render history()}
  {/if}
</div>

{#if planning.asked?.id === task.id}
  <PlanBox {screen} asked={planning.asked} />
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

  /* Holds the labels only screen readers get, so they scroll with the task instead of reaching past the window. */
  .body {
    position: relative;
    padding: var(--mica-space-4) var(--mica-space-5) var(--mica-space-6);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  /* The page: one column until there's room for the details beside the text
     (Material's expanded width, 840px), then a column each. The page scrolls
     as one, and the details stay in view beside it. TaskPage is the container. */
  .body.page {
    --reading: 680px;
    --side: max(var(--mica-space-4), (100% - var(--reading)) / 2);
    padding: 0;
    gap: 0;
  }

  .text {
    position: relative;
    outline: none;
    padding: var(--mica-space-2) var(--side) var(--mica-space-6);
  }

  .quick {
    display: flex;
    flex-wrap: wrap;
    gap: var(--mica-space-2);
  }

  .column {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-5);
  }

  /* The box has an edge of its own, so its rows go without a fill. */
  .page > :global(.details) {
    --mica-list-item-container: transparent;
    position: relative;
    margin: 0 var(--side) var(--mica-space-6);
  }

  /* They reach the box's edges, so their words line up with the rest of it. */
  .page > :global(.details .mica-list-group),
  .page > :global(.details .entries) {
    margin-inline: calc(-1 * var(--mica-space-4));
  }

  .title {
    font: var(--mica-type-title-large);
    letter-spacing: var(--mica-tracking-title-large);
  }

  .page .title {
    font: var(--mica-type-headline-medium);
    letter-spacing: var(--mica-tracking-headline-medium);
  }

  @container task-page (max-width: 599px) {
    .page .title {
      font: var(--mica-type-headline-small);
      letter-spacing: var(--mica-tracking-headline-small);
    }
  }

  @container task-page (min-width: 840px) {
    .body.page {
      display: grid;
      /* Material keeps a supporting pane 360px wide. */
      grid-template-columns: minmax(0, 1fr) 360px;
      align-items: start;
    }

    .page > :global(.details) {
      position: sticky;
      top: calc(var(--mica-header-height) + var(--mica-space-2));
      box-sizing: border-box;
      max-height: calc(100cqh - var(--mica-header-height) - var(--mica-space-6));
      overflow-y: auto;
      margin: var(--mica-space-2) var(--mica-space-4) var(--mica-space-4) 0;
    }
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

  .none {
    color: var(--mica-on-surface-variant);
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

  .subs {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }
</style>
