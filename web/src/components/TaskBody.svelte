<script lang="ts">
  // A task or note itself: its title and description, its properties, and
  // what hangs off it (checklist, links, time, subtasks, history). In the
  // side bar it is one column. As a page the text has a column of its own
  // and the rest sits in a pane beside it, or under it where there's no
  // room. The title and description come first either way.
  // Every property edits in place and syncs as it changes.
  import { Badge, Button, Card, Checkbox, Combobox, DateField, DurationPicker, Field, Icon, ListGroup, ListRow, ParentLine, PriorityIcon, ProgressCount, RelativeTime, SegmentedControl, Select, Sheet, StatusIcon, TextField, TimeField } from 'mica';
  import 'mica/prose.css';
  import { untrack } from 'svelte';
  import * as act from '../lib/actions';
  import { reopenHome } from '../lib/closing';
  import { agentHistory } from '../lib/agent-history';
  import type { AgentChanges } from '../lib/api';
  import { moveTask } from '../lib/move';
  import { renderMarkdown } from '../lib/markdown';
  import { addedAreas, removeArea, topicAreas } from '../lib/areas';
  import { interestHue } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import { copyTaskLink } from '../lib/share';
  import { isNote, TASK_STATUSES, type Interest, type Task, type TaskKind } from '../lib/types';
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
  import Links from './Links.svelte';
  import TimeTracker from './TimeTracker.svelte';

  let {
    screen,
    task,
    page = false,
    phone = false,
    onclose,
    ref = $bindable(),
  }: {
    screen: Screen;
    task: Task;
    /** Laid out as a page: the text, with the details in a pane beside it. */
    page?: boolean;
    /** A page on a phone: the details wait in a sheet at the bottom. */
    phone?: boolean;
    /** Puts it away, making the change in the same move: the delete that closes it. */
    onclose: (also?: () => void) => void;
    /** The element all of it sits in. */
    ref?: HTMLElement;
  } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);

  const key = $derived(screen.key(task));
  const project = $derived(screen.projectOf(task));
  const parent = $derived(task.parent_id ? replica.tasks.get(task.parent_id) : undefined);
  const children = $derived(screen.childrenOf(task));
  const progress = $derived(screen.progressOf(task));
  /** The server's list of what agents changed here, once it has come. */
  let agentList = $state.raw<{ task: string; list: AgentChanges } | null>(null);
  const offline = $derived(screen.session.sync.connection === 'offline');
  $effect(() => {
    // Asked for as the task opens, and again shortly after it changes or the server is back.
    const id = task.id;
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
  const labels = $derived(screen.labelsFor(task));
  const unusedLabels = $derived(
    labels.filter((l) => !task.labels.includes(l.id)).map((l) => ({ value: l.id, label: l.name })),
  );
  const html = $derived(renderMarkdown(task.description));

  const note = $derived(isNote(task));
  /** A note is open or done; the rest of the statuses are for work. */
  const statusOptions = $derived(
    TASK_STATUSES.filter((s) => !note || s === 'todo' || s === 'done' || s === task.status).map((s) => ({
      value: s,
      label: note && s === 'todo' ? 'Open' : STATUS_NAMES[s],
    })),
  );
  let kindRefusals = $state(0);
  const kindOptions: { value: TaskKind; label: string }[] = [
    { value: 'task', label: 'Task' },
    { value: 'note', label: 'Note' },
  ];
  const priorityOptions = PRIORITY_ORDER.map((p) => ({ value: p, label: PRIORITY_NAMES[p] }));
  const spaceOptions = $derived(screen.spaces.map((s) => ({ value: s.id, label: s.name })));
  /** His day in the task's space, so "2d" means two of them; days are off until he sets it. */
  const dayMinutes = $derived((task.space_id ? replica.spaces.get(task.space_id)?.day_min : null) ?? 0);
  let estimateError = $state('');
  /** Todo and In progress count toward the week only with an estimate: say so, never stop it. */
  const wantsEstimate = $derived(task.estimate === null && (task.status === 'todo' || task.status === 'in_progress'));
  /** The areas it's in through its topic, which only the topic changes, then the ones added by hand. */
  const theirs = $derived(project ? topicAreas(project, replica) : []);
  const added = $derived(addedAreas(task, replica));
  const projectOptions = $derived([
    { value: null as string | null, label: 'None' },
    ...screen.projectsFor(task).map((p) => ({ value: p.id as string | null, label: p.name })),
  ]);

  let editingDescription = $state(false);
  let detailsOpen = $state(false);
  let draft = $state('');
  let newChild = $state('');
  let copied = $state(false);
  let labelPick = $state<string | undefined>();

  // Another task here (its parent, a subtask) starts with its description read, not edited.
  $effect(() => {
    void task.id;
    editingDescription = false;
  });

  function editDescription() {
    draft = task.description;
    editingDescription = true;
  }

  function saveDescription() {
    act.describe(replica, task, draft);
    editingDescription = false;
  }

  async function copyLink() {
    await copyTaskLink(key);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  function addChild(e: SubmitEvent) {
    e.preventDefault();
    const id = act.addSubtask(replica, task, newChild);
    if (!id) return;
    newChild = '';
    const { names, undo } = reopenHome(replica, replica.tasks.get(id)!);
    if (names.length) ui.say(`Reopened ${names.join(' and ')}`, undo);
  }

  /** Takes it out of an area it was put in by hand; a note keeps somewhere to live. */
  function leave(area: Interest) {
    if (note && !project && added.length === 1) return ui.say('A note needs a topic or an area');
    const id = task.id;
    ui.say(`Took ${key} out of ${area.name}`, replica.withUndo(() => removeArea(replica, 'task', id, area.id)));
  }

  function addLabel(id: string) {
    act.toggleLabel(replica, task, id);
    labelPick = undefined;
  }

  function remove() {
    const it = task;
    onclose(() => act.remove(replica, it));
    ui.say(`Deleted ${key}`, () => act.restore(replica, it));
  }

  // Escape in a field leaves the field; anywhere else is for what shows the task.
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      const t = e.target as HTMLElement;
      if (!t.matches('input, textarea')) return;
      t.blur();
      e.stopPropagation();
      e.preventDefault();
    } else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && editingDescription) {
      saveDescription();
      e.preventDefault();
    }
  }
</script>

{#snippet statusPick(id: string)}
  <Select
    {id}
    size="sm"
    label="Status"
    options={statusOptions}
    value={task.status}
    onchange={(v) => act.setStatus(replica, task, v)}
  >
    {#snippet icon(o)}<StatusIcon status={o.value} />{/snippet}
  </Select>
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
    <ParentLine tag={screen.key(parent)} title={parent.title} onclick={() => (ui.open = parent.id)} />
  {/if}

  <!-- Text until he's on it. It grows with a long title; Enter finishes it, and a pasted line break becomes a space. -->
  <div class="title">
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
  </div>

  {#if phone}
    <div class="quick">
      {@render statusPick('q-status')}
      {#if !note}{@render priorityPick('q-priority')}{/if}
      <Button onclick={() => (detailsOpen = true)}>Details</Button>
    </div>
  {/if}

  <div class="description">
    {#if editingDescription}
      <TextField
        multiline
        label="Description"
        hideLabel
        description="Markdown · ⌘↵ to save"
        placeholder="Notes, in Markdown"
        class="md-edit"
        bind:value={draft}
        onblur={saveDescription}
        autofocus
      />
    {:else if task.description.trim()}
      <!-- Safe: renderMarkdown escapes everything and adds only its own tags. -->
      <div class={["mica-prose md", page && "large"]}>{@html html}</div>
      <Button variant="ghost" size="sm" onclick={editDescription}>Edit description</Button>
    {:else}
      <Button variant="ghost" size="sm" onclick={editDescription}>Add a description…</Button>
    {/if}
  </div>
{/snippet}

<!-- Its properties and estimate. -->
{#snippet details()}
  <div class="props">
    <Field label="Status" inline id="p-status">
      {#snippet children({ id })}
        {@render statusPick(id)}
      {/snippet}
    </Field>

    {#if !note}
    <Field label="Priority" inline id="p-priority">
      {#snippet children({ id })}
        {@render priorityPick(id)}
      {/snippet}
    </Field>
    {/if}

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

    {#if !note}
    <Field label="Due" inline id="p-due">
      {#snippet children({ id })}
        <DateField
          {id}
          size="sm"
          label="Due"
          weekStart={screen.weekStart}
          value={task.due ?? undefined}
          warnPast={!isClosed(task)}
          onchange={(v) => act.setDue(replica, task, v ?? null)}
        />
      {/snippet}
    </Field>

    <Field label="Do on" inline id="p-do-on">
      {#snippet children({ id })}
        <div class="when">
          <DateField
            {id}
            size="sm"
            label="Do on"
            weekStart={screen.weekStart}
            value={task.do_on ?? undefined}
            onchange={(v) => act.setDoOn(replica, task, v ?? null)}
          />
          <TimeField
            size="sm"
            label="At"
            value={task.do_at ?? undefined}
            onchange={(v) => act.setDoAt(replica, task, v ?? null, today(screen.now))}
          />
        </div>
      {/snippet}
    </Field>
    {/if}

    <Field label="Space" inline id="p-space">
      {#snippet children({ id })}
        <Select
          {id}
          size="sm"
          label="Space"
          options={spaceOptions}
          value={task.space_id ?? undefined}
          onchange={(v) => {
            const note = moveTask(replica, task, { space: v, project: null });
            if (note) ui.say(note);
          }}
        />
      {/snippet}
    </Field>

    <Field label="Topic" inline id="p-project">
      {#snippet children({ id })}
        <Select
          {id}
          size="sm"
          label="Topic"
          searchable={projectOptions.length > 8}
          options={projectOptions}
          value={project?.id ?? null}
          onchange={(v) => act.setProject(replica, task, v)}
        />
      {/snippet}
    </Field>

    <Field
      label="Area"
      inline
      mode="group"
      class="areas"
      description={theirs.length ? `The topic ${project!.name} brings ${theirs.map((a) => a.name).join(' and ')}` : undefined}
    >
      {#snippet children()}
        {#each theirs as area (area.id)}
          <Badge size="sm" variant="outline" color={interestHue(area)}>{area.name}</Badge>
        {/each}
        {#each added as area (area.id)}
          <Badge size="sm" color={interestHue(area)} removeLabel="Take out of {area.name}" onremove={() => leave(area)}>{area.name}</Badge>
        {/each}
        <Button variant="ghost" size="sm" onclick={() => (ui.ask = { kind: 'task-areas', id: task.id })}>
          {theirs.length || added.length ? 'Change' : 'Choose areas'}
        </Button>
      {/snippet}
    </Field>
    <Field label="Kind" inline id="p-kind">
      {#snippet children()}
        <!-- A refused switch remounts it, so it shows the kind the task kept. -->
        {#key kindRefusals}
          <SegmentedControl
            size="sm"
            label="Task or note"
            options={kindOptions}
            value={(note ? 'note' : 'task') as TaskKind}
            onchange={(v) => {
              const why = act.setKind(replica, task, v);
              if (why) {
                ui.say(why);
                kindRefusals++;
              }
            }}
          />
        {/key}
      {/snippet}
    </Field>
  </div>

  {#if !note}
  <div class="estimate">
    <DurationPicker
      label="Estimate"
      size="sm"
      value={task.estimate ?? undefined}
      {dayMinutes}
      description={wantsEstimate ? `${STATUS_NAMES[task.status]} without an estimate isn't counted in the week.` : undefined}
      error={estimateError || undefined}
      onchange={(v) => {
        estimateError = act.setEstimate(replica, task, v ?? null) ? '' : 'An estimate can be up to 31 days.';
      }}
    />
  </div>
  {/if}
{/snippet}

<!-- Its links and the time on it. -->
{#snippet spent()}
  <Links {screen} {task} />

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
            <ProgressCount format="long" value={progress.done} max={progress.total} label="Subtasks of {key}" />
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
            {#snippet end()}
              <span class="mono">{screen.key(kid)}</span>
            {/snippet}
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

<!-- Putting it away. -->
{#snippet putAway()}
  <div class="delete">
    <!-- The side bar has this in its header. -->
    {#if page}<Button variant="ghost" size="sm" onclick={copyLink}>{copied ? 'Copied' : 'Copy link'}</Button>{/if}
    <Button variant="ghost" size="sm" onclick={remove}>Delete {note ? 'note' : 'task'}</Button>
  </div>
{/snippet}

<!-- What sits beside a page's text, or in a phone's sheet. -->
{#snippet aside()}
  <div class="column">
    {@render details()}
    {@render spent()}
    {@render history()}
    {@render putAway()}
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="body" class:page bind:this={ref} {onkeydown}>
  {#if page}
    <!-- Focused as the page opens, so Space, Page Down and the arrows scroll it at once: autofocus is where mica's page motion puts focus. -->
    <div {@attach (el) => el.setAttribute('autofocus', '')} class="text" role="group" aria-label="{key} {task.title}" tabindex="-1">
      <div class="column">
        {@render words()}
        <Checklist {screen} {task} />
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
    {@render spent()}
    {@render subtasks()}
    {@render history()}
    {@render putAway()}
  {/if}
</div>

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

  .none {
    color: var(--mica-on-surface-variant);
  }

  /* As tall as the other rows' controls, so labels alone don't pull Due up under them. */
  .props :global(.labels .mica-field-control),
  .props :global(.areas .mica-field-control) {
    min-height: var(--mica-control-md);
  }

  /* On a line of its own, its words start near where the areas do. */
  .props :global(.areas .mica-button) {
    margin-left: calc(-1 * var(--mica-space-2));
  }

  .props :global(.add-label) {
    width: 140px;
  }

  .description {
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
  }

  /* The button's words, not its clear edge, line up with the text above. */
  .description > :global(.mica-button) {
    margin-left: calc(-1 * var(--mica-space-3));
  }

  .md,
  .description > :global(.md-edit) {
    width: 100%;
  }

  .subs {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  .delete {
    display: flex;
    flex-wrap: wrap;
    gap: var(--mica-space-2);
    align-self: flex-start;
    margin-left: calc(-1 * var(--mica-space-3));
  }
</style>
