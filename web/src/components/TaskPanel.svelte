<script lang="ts">
  // The panel on the right that opens a task: a mica SidePanel, beside the
  // list on wide screens and over it on narrower ones (the whole screen on
  // phones). The title and description come first, so a task reads without
  // scrolling; the properties follow. Every property edits in place and
  // syncs as it changes.
  import { Badge, Button, Checkbox, Combobox, DateField, DurationPicker, Field, Icon, ListGroup, ListRow, ParentLine, PriorityIcon, ProgressCount, SegmentedControl, Select, SidePanel, StatusIcon, TextField, TimeField } from 'mica';
  import 'mica/prose.css';
  import * as act from '../lib/actions';
  import { taskArchived } from '../lib/archive';
  import { moveTask } from '../lib/move';
  import { renderMarkdown } from '../lib/markdown';
  import { interestOptions, setInterest } from '../lib/interests';
  import { focusPanel } from '../lib/panel';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote, TASK_STATUSES, type Task, type TaskKind } from '../lib/types';
  import {
    PRIORITY_NAMES,
    PRIORITY_ORDER,
    STATUS_NAMES,
    sinceText,
    describeAgentEdit,
    isClosed,
    today,
  } from '../lib/view';
  import Checklist from './Checklist.svelte';
  import Links from './Links.svelte';
  import TimeTracker from './TimeTracker.svelte';

  let { screen, task }: { screen: Screen; task: Task } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);

  const key = $derived(screen.key(task));
  const project = $derived(screen.projectOf(task));
  const parent = $derived(task.parent_id ? replica.tasks.get(task.parent_id) : undefined);
  const children = $derived(screen.childrenOf(task));
  const progress = $derived(screen.progressOf(task));
  const marks = $derived(screen.marks.get(task.id) ?? []);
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
  /** A task in a project takes the project's interest, even none; only a loose task has its own. */
  const fromProject = $derived(project && !project.deleted ? project : null);
  const interestId = $derived(fromProject ? fromProject.interest_id : task.interest_id);
  const interestChoices = $derived(interestOptions(replica.interests.values(), interestId));
  const projectOptions = $derived([
    { value: null as string | null, label: 'None' },
    ...screen.projectsFor(task).map((p) => ({ value: p.id as string | null, label: p.name })),
  ]);

  let editingDescription = $state(false);
  let draft = $state('');
  let newChild = $state('');
  let copied = $state(false);
  let labelPick = $state<string | undefined>();
  let body: HTMLElement | undefined = $state();
  let titleBox: HTMLInputElement | HTMLTextAreaElement | null = $state(null);

  /** A title is one line of text, however it was typed or pasted. */
  function oneLine(text: string): string {
    return text.replace(/\s*[\r\n]+\s*/g, ' ');
  }

  /** The title box as tall as its text, so a long title wraps instead of running out of view. */
  function fitTitle() {
    if (!titleBox) return;
    titleBox.style.height = 'auto';
    // Not laid out yet (the panel still opening): leave it to the observer below.
    if (titleBox.scrollHeight) titleBox.style.height = `${titleBox.scrollHeight}px`;
  }
  $effect(() => {
    void task.title;
    fitTitle();
  });
  // Fit again when its width changes: the panel opening, resized, or the phone turned.
  $effect(() => {
    const box = titleBox;
    if (!box || typeof ResizeObserver === 'undefined') return;
    let width = -1;
    const watch = new ResizeObserver(([entry]) => {
      if (!entry || entry.contentRect.width === width) return;
      width = entry.contentRect.width;
      fitTitle();
    });
    watch.observe(box);
    return () => watch.disconnect();
  });
  /** The panel closes itself (Escape, the scrim, its close button); the task goes once it has gone. */
  let open = $state(true);

  // The panel takes focus when it opens; moving to another task (its
  // parent, a subtask) puts focus back on it, so Escape and the screen
  // reader land here. Beside the list it leaves focus on the list.
  $effect(() => {
    void task.id;
    editingDescription = false;
    open = true;
    focusPanel(body);
  });

  function close() {
    ui.open = null;
  }

  function editDescription() {
    draft = task.description;
    editingDescription = true;
  }

  function saveDescription() {
    act.describe(replica, task, draft);
    editingDescription = false;
  }

  async function copyLink() {
    await navigator.clipboard?.writeText(`${location.origin}/t/${key}`);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  function addChild(e: SubmitEvent) {
    e.preventDefault();
    if (act.addSubtask(replica, task, newChild)) newChild = '';
  }

  function addLabel(id: string) {
    act.toggleLabel(replica, task, id);
    labelPick = undefined;
  }

  /** Archived itself or with its parent, project or interest. */
  const archived = $derived(taskArchived(task, replica));

  function archive() {
    const it = task;
    act.archiveTask(replica, it);
    close();
    ui.say(`Archived ${key}`, () => act.unarchiveTask(replica, it));
  }

  function unarchive() {
    act.unarchiveTask(replica, task);
    ui.say(`Brought back ${key}`);
  }

  function remove() {
    const it = task;
    act.remove(replica, it);
    close();
    ui.say(`Deleted ${key}`, () => act.restore(replica, it));
  }

  // Escape in a field leaves the field; anywhere else the sheet closes on it.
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

<SidePanel
  bind:open
  label="{key} {task.title}"
  width="var(--panel-width)"
  fullscreenBelow={760}
  padded={false}
  class="task-panel"
  onclose={() => {
    if (ui.open === task.id) close();
  }}
>
  {#snippet header()}
    <StatusIcon status={task.status} />
    <span class="id mono">{key}</span>
    {#if project}<span class="where">· {project.name}</span>{/if}
    {#if archived}<Badge color="gray" variant="soft">Archived</Badge>{/if}
  {/snippet}
  {#snippet actions()}
    <Button variant="ghost" size="sm" onclick={copyLink}>{copied ? 'Copied' : 'Copy link'}</Button>
  {/snippet}

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="body" bind:this={body} {onkeydown}>
    {#if parent}
      <ParentLine tag={screen.key(parent)} title={parent.title} onclick={() => (ui.open = parent.id)} />
    {/if}

    <!-- One row that grows to show the whole title; Enter still finishes it, and a pasted line break becomes a space. -->
    <TextField
      size="lg"
      label="Title"
      hideLabel
      multiline
      rows={1}
      class="title"
      bind:ref={titleBox}
      value={task.title}
      oninput={() => fitTitle()}
      onchange={(e: Event & { currentTarget: HTMLTextAreaElement }) => act.rename(replica, task, oneLine(e.currentTarget.value))}
      onkeydown={(e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) => {
        if (e.key === 'Enter') {
          e.preventDefault();
          e.currentTarget.blur();
        }
      }}
    />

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
        <div class="mica-prose md">{@html html}</div>
        <Button variant="ghost" size="sm" onclick={editDescription}>Edit description</Button>
      {:else}
        <Button variant="ghost" size="sm" onclick={editDescription}>Add a description…</Button>
      {/if}
    </div>

    <div class="props">
      <Field label="Status" inline id="p-status">
        {#snippet children({ id })}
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
      </Field>

      {#if !note}
      <Field label="Priority" inline id="p-priority">
        {#snippet children({ id })}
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

      <Field label="Project" inline id="p-project">
        {#snippet children({ id })}
          <Select
            {id}
            size="sm"
            label="Project"
            searchable={projectOptions.length > 8}
            options={projectOptions}
            value={project?.id ?? null}
            onchange={(v) => act.setProject(replica, task, v)}
          />
        {/snippet}
      </Field>

      <Field
        label="Interest"
        inline
        id="p-interest"
        description={fromProject ? `Set by the project ${fromProject.name}` : undefined}
      >
        {#snippet children({ id, describedBy })}
          <Select
            {id}
            size="sm"
            label="Interest"
            aria-describedby={describedBy}
            searchable={interestChoices.length > 8}
            options={interestChoices}
            value={interestId}
            disabled={!!fromProject}
            onchange={(v) => setInterest(replica, 'task', task, v)}
          />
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

    <Checklist {screen} {task} />

    <Links {screen} {task} />

    {#if !note}
      <TimeTracker {screen} {task} />
    {/if}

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
                {#if screen.markOf(kid)}
                  <Badge size="sm" variant="soft" color="var(--agent)">
                    {#snippet icon()}<Icon name="bot" size="sm" />{/snippet}
                    {screen.markOf(kid)!.agent}
                  </Badge>
                {/if}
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

    <ListGroup title="History" collapsible={false}>
      {#each marks as m (m.key)}
        <ListRow size="sm">
          {#snippet leading()}
            <Badge size="sm" variant="soft" color="var(--agent)">
              {#snippet icon()}<Icon name="bot" size="sm" />{/snippet}
              {m.agent}
            </Badge>
          {/snippet}
          {describeAgentEdit(m)}
          {#snippet description()}agent · {sinceText(m.at, screen.now.getTime())}{/snippet}
          {#snippet end()}
            <Button variant="ghost" size="sm" onclick={() => replica.dismissAgentEdit(m.key)}>Keep</Button>
            <Button variant="ghost" size="sm" onclick={() => replica.undoAgentEdit(m.key)}>Undo</Button>
          {/snippet}
        </ListRow>
      {/each}
      {#if task.updated > task.created}
        <ListRow size="sm">Last changed {sinceText(task.updated, screen.now.getTime())}</ListRow>
      {/if}
      <ListRow size="sm">Created {new Date(task.created).toLocaleDateString()}</ListRow>
    </ListGroup>

    <div class="delete">
      {#if task.archived_at != null}
        <Button variant="ghost" size="sm" onclick={unarchive}>Unarchive</Button>
      {:else if !archived}
        <Button variant="ghost" size="sm" onclick={archive}>Archive {note ? 'note' : 'task'}</Button>
      {/if}
      <Button variant="ghost" size="sm" onclick={remove}>Delete {note ? 'note' : 'task'}</Button>
    </div>
  </div>
</SidePanel>

<style>
  /* The day and the time share a row, and the time drops under the day where the row is too narrow, as on a phone. */
  .when {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-2);
    min-width: 0;
  }

  .id {
    font-size: var(--mica-font-size-xs);
    font-weight: 500;
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
  }

  .where {
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Holds the labels only screen readers get, so they scroll with the panel instead of reaching past the window. */
  .body {
    position: relative;
    padding: var(--mica-space-4) var(--mica-space-5) var(--mica-space-6);
    display: flex;
    flex-direction: column;
    gap: 14px;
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
  .props :global(.labels .mica-field-control) {
    min-height: var(--mica-control-md);
  }

  /* One row to start, not a textarea's usual three; fitTitle grows it. */
  .body :global(.mica-text-field.title textarea) {
    min-height: 0;
    resize: none;
    overflow: hidden;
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
