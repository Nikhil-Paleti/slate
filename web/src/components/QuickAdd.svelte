<script lang="ts">
  // The quick-add box (C): one line that reads "!high #errand fri @home" as
  // it's typed, colouring each word it understood, with the task's status,
  // priority, labels, due date and project under it. Enter creates it;
  // ⌘↵ creates it and keeps the box open for the next one. The Task / Note
  // switch makes a note instead, which keeps no status, priority or due day.
  // A closed topic or area can be picked too, after the open ones: a task
  // reopens it, a note doesn't. As in the API, a task starts in Todo with an estimate and in Backlog
  // without one, and Todo or In progress need an estimate.
  import { keyHint } from '../lib/keyboard.svelte';
  import { Badge, Button, Combobox, DateField, Dialog, PriorityIcon, SegmentedControl, StatusIcon, TextField, parseDuration, type Option } from 'mica';
  import { MAX_ESTIMATE, createHabit } from '../lib/actions';
  import { reopenHome, topicClosed } from '../lib/closing';
  import { scheduleText } from '../lib/habits';
  import { untrack } from 'svelte';
  import { canvasId, placeAt, placeBeside, unplace } from '../lib/canvas';
  import { addLink } from '../lib/links';
  import { createTask, dayName, labelColor, parseQuickAdd, tokenMarks } from '../lib/quickadd';
  import type { Screen } from '../lib/screen.svelte';
  import type { Interest, Priority, Project, TaskKind, TaskStatus } from '../lib/types';
  import { PRIORITY_NAMES, PRIORITY_ORDER, STATUS_NAMES, clockLabel, visible } from '../lib/view';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);

  let text = $state(untrack(() => screen.ui.adding ?? ''));
  let notes = $state('');
  // A board column's + says which status or priority to start with; read it once.
  const preset = untrack(() => screen.ui.addTo);
  untrack(() => (screen.ui.addTo = null));
  // New note, or adding from a project's notes, starts as a note.
  let kind = $state<TaskKind>(
    untrack(() =>
      screen.ui.addingNote || ((screen.ui.project !== null || screen.ui.page === 'interest') && screen.ui.pageTab === 'notes') ? 'note' : 'task',
    ),
  );
  untrack(() => (screen.ui.addingNote = false));
  const note = $derived(kind === 'note');
  /** The canvas card Tab was pressed on: the new one goes beside it, linked. */
  const beside = $derived.by(() => {
    const b = preset?.beside;
    const t = b ? replica.tasks.get(b.id) : undefined;
    return b && t && !t.deleted ? { ...b, title: t.title } : null;
  });
  const KINDS: Option<TaskKind>[] = [
    { value: 'task', label: 'Task' },
    { value: 'note', label: 'Note' },
  ];
  /** A status picked on the chip or by a board column; until then it follows the estimate. */
  let pickedStatus = $state<TaskStatus | null>(preset?.status ?? null);
  let estimateText = $state('');
  let priority = $state<Priority | null>(preset?.priority ?? null);
  let chosenSpace = $state<string | null>(null);
  /** A due date, or a topic or area, picked below the title; '' picks none. Each wins over the text. */
  let chosenDue = $state<string | null>(null);
  let chosenHome = $state<string | null>(null);

  // Adding while looking at a project puts the task in it, in its space.
  const viewProject = $derived.by(() => {
    const p = ui.project ? replica.projects.get(ui.project) : undefined;
    return p && !p.deleted ? p : null;
  });
  // Adding on an interest's page puts a task with no project under that interest.
  const viewInterest = $derived.by(() => {
    const i = ui.page === 'interest' && ui.interest ? replica.interests.get(ui.interest) : undefined;
    return i && !i.deleted ? i : null;
  });
  /** With All spaces showing, the interest's first space. */
  const interestSpace = $derived(viewInterest ? (screen.interestFacts.get(viewInterest.id)?.spaces[0] ?? null) : null);
  const spaceId = $derived(
    chosenSpace ??
      viewProject?.space_id ??
      (screen.space !== 'all' ? screen.space : null) ??
      interestSpace ??
      screen.spaces[0]?.id ??
      null,
  );
  const space = $derived(screen.spaces.find((s) => s.id === spaceId));
  /** Minutes, or null when blank or unreadable ("2d" needs the space's day length). */
  const estimate = $derived(parseDuration(estimateText, { dayMinutes: space?.day_min ?? 0 }));
  const estimateBad = $derived(
    estimateText.trim() !== '' && (estimate === null || estimate < 1 || estimate > MAX_ESTIMATE),
  );
  const status = $derived<TaskStatus>(pickedStatus ?? (estimate ? 'todo' : 'backlog'));
  const labels = $derived(
    [...replica.labels.values()].filter((l) => !l.deleted && (l.space_id === null || l.space_id === spaceId)),
  );
  const projects = $derived(spaceId ? visible(replica.projects.values(), spaceId) : []);
  const areas = $derived(screen.interests);
  const openTopics = $derived(projects.filter((p) => !topicClosed(p, replica)));
  const openAreas = $derived(areas.filter((a) => a.state !== 'archived'));
  /** An @name means an open topic or area if one goes by it, else a closed one. */
  const parsed = $derived.by(() => {
    const read = (projects: Project[], areas: Interest[]) => parseQuickAdd(text, { labels, projects, areas, today: screen.now, note });
    const open = read(openTopics, openAreas);
    return open.project || open.area ? open : read(projects, areas);
  });
  /** A repeat in the line makes a habit instead of a task. */
  const habit = $derived(!note && parsed.repeat !== null);
  /** Todo and In progress count toward the week, so they need an estimate. */
  const needsEstimate = $derived(!note && !habit && !estimate && (status === 'todo' || status === 'in_progress'));

  const shownPriority = $derived<Priority>(priority ?? parsed.priority ?? 0);
  const project = $derived(
    chosenHome !== null
      ? (projects.find((p) => p.id === chosenHome) ?? null)
      : (parsed.project ?? (!parsed.area && viewProject?.space_id === spaceId ? viewProject : null)),
  );
  /** The area it goes right in, with no topic. */
  const area = $derived(
    project
      ? null
      : chosenHome !== null
        ? (areas.find((a) => a.id === chosenHome) ?? null)
        : (parsed.area ?? viewInterest),
  );
  const due = $derived(chosenDue !== null ? chosenDue || null : parsed.due);
  /** A note lives on a project's or an interest's page, so it needs one. */
  const homeless = $derived(note && !project && !area);
  /** The closed topic or area it goes in, by name. */
  const closedHome = $derived(
    project && topicClosed(project, replica) ? project.name : area?.state === 'archived' ? area.name : null,
  );
  /** Topics, then areas for what fits no topic, then the closed ones. */
  const homes = $derived([
    { value: '', label: 'No topic or area' },
    ...openTopics.map((p) => ({ value: p.id, label: p.name })),
    ...openAreas.map((a) => ({ value: a.id, label: a.name, hint: 'Area' })),
    ...projects.filter((p) => !openTopics.includes(p)).map((p) => ({ value: p.id, label: p.name, hint: 'Closed' })),
    ...areas.filter((a) => !openAreas.includes(a)).map((a) => ({ value: a.id, label: a.name, hint: 'Closed area' })),
  ]);
  const nextNumber = $derived.by(() => {
    let n = 0;
    for (const i of replica.tasks.values()) if (i.space_id === spaceId && i.number !== null) n = Math.max(n, i.number);
    return n + 1;
  });

  const uid = $props.id();
  const titleId = `${uid}-title`;
  const focusTitle = () => document.getElementById(titleId)?.focus();

  const STATUSES: TaskStatus[] = ['todo', 'in_progress', 'backlog'];
  const nextOf = <T,>(list: readonly T[], v: T) => list[(list.indexOf(v) + 1) % list.length]!;

  function nextSpace() {
    const list = screen.spaces;
    if (list.length < 2) return;
    chosenSpace = list[(list.findIndex((s) => s.id === spaceId) + 1) % list.length]!.id;
    chosenHome = null;
  }

  function close() {
    ui.adding = null;
  }

  /** Creates the task; `again` keeps the box open, empty, for the next one. */
  function create(again = false) {
    if (habit && spaceId) return makeHabit(again);
    if (!spaceId || homeless || (!note && (needsEstimate || estimateBad))) return;
    const id = createTask(
      replica,
      { ...parsed, project, due },
      {
        spaceId,
        status,
        priority,
        notes,
        projectId: project?.id ?? null,
        kind,
        interestId: area?.id ?? null,
        estimate: note ? null : estimate,
      },
    );
    if (!id) {
      focusTitle();
      return;
    }
    const title = parsed.title;
    const opened = reopenHome(replica, replica.tasks.get(id)!);
    const undo: (() => void)[] = [() => replica.edit('task', id, { deleted: true }), opened.undo];
    const b = beside;
    if (b) {
      if (b.at) placeAt(replica, b.home, id, b.at);
      else placeBeside(replica, b.home, b.id, id);
      const link = addLink(replica, b.id, id, 'relates');
      undo.push(() => unplace(replica, canvasId(b.home.id), [id]));
      if (link) undo.push(() => replica.edit('link', link, { deleted: true }));
    }
    // One the filters leave out would seem to have gone nowhere, so it says so.
    const hidden = screen.hides(id);
    if (!hidden) ui.selected = id;
    const also = opened.names.length ? ` and reopened ${opened.names.join(' and ')}` : '';
    ui.say(`Created ${note ? 'note ' : ''}“${title}”${also}${hidden ? '. The filters on this page hide it.' : ''}`, () => undo.forEach((f) => f()));
    if (!again) return close();
    text = '';
    notes = '';
    chosenDue = null;
    estimateText = '';
    focusTitle();
  }

  /** Makes the habit the line describes, on its schedule, starting today. */
  function makeHabit(again: boolean) {
    const name = parsed.title.trim();
    const id = spaceId && parsed.repeat ? createHabit(replica, spaceId, name, parsed.repeat, 1, screen.day, [...replica.habits.values()]) : null;
    if (!id) return focusTitle();
    ui.say(`Created habit “${name}”`, () => replica.edit('habit', id, { deleted: true }));
    if (!again) return close();
    text = '';
    notes = '';
    focusTitle();
  }

  /** ⌘↵ creates and keeps the box open from either field; a plain ↵ creates from the title. */
  function keys(e: KeyboardEvent, title: boolean) {
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) create(true);
    else if (e.key === 'Enter' && title && !e.shiftKey && !e.altKey) create();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<Dialog
  bind:open={() => ui.adding !== null, (v) => !v && close()}
  title={note ? 'New note' : habit ? 'New habit' : 'New task'}
  headerless
  placement="top"
>
  <form
    onsubmit={(e) => {
      e.preventDefault();
      create();
    }}
  >
    <div class="crumb">
      <Button variant="ghost" size="sm" class="space" title="Change space" onclick={nextSpace}>{space?.name ?? 'No space yet'}</Button>
      <span aria-hidden="true">›</span> {note ? 'New note' : habit ? 'New habit' : 'New task'}
      {#if area}<span class="interest">in {area.name}</span>{/if}
      {#if beside}<span class="linked">linked to {beside.title}</span>{/if}
      {#if space && !habit}<span class="num">{space.key}-{nextNumber}</span>{/if}
    </div>

    <TextField
      id={titleId}
      label="Title"
      hideLabel
      size="lg"
      placeholder={note ? 'Note, or a link' : 'Task title'}
      autocomplete="off"
      spellcheck="false"
      autofocus
      bind:value={text}
      highlight={tokenMarks(text, parsed.tokens)}
      onkeydown={(e: KeyboardEvent) => keys(e, true)}
    />

    <TextField
      label="Notes"
      hideLabel
      multiline
      rows={2}
      placeholder="Notes (markdown)"
      bind:value={notes}
      onkeydown={(e: KeyboardEvent) => keys(e, false)}
    />

    <div class="chips">
      {#if habit && parsed.repeat}
        <Badge variant="outline">Habit: {scheduleText({ schedule: parsed.repeat, target: 1 })}</Badge>
      {:else}
        <SegmentedControl label="Kind" options={KINDS} value={kind} onchange={(k) => (kind = k)} />
        {#if !note}
          <Button title="Status" onclick={() => (pickedStatus = nextOf(STATUSES, status))}>
            {#snippet icon()}<StatusIcon {status} label="" />{/snippet}
            {STATUS_NAMES[status]}
          </Button>
          <Button title="Priority" onclick={() => (priority = nextOf(PRIORITY_ORDER, shownPriority))}>
            {#snippet icon()}<PriorityIcon priority={shownPriority} label="" />{/snippet}
            {PRIORITY_NAMES[shownPriority]}
          </Button>
        {/if}
        {#if !note && parsed.doOn && parsed.doAt}<Badge variant="outline">Do {dayName(parsed.doOn)}, {clockLabel(parsed.doAt)}</Badge>{/if}
        {#each parsed.labels as label (label.id)}<Badge color={label.color || 'gray'}>{label.name}</Badge>{/each}
        {#each parsed.newLabels as name (name)}<Badge variant="outline" color={labelColor(name)}>+ {name}</Badge>{/each}
        {#if !note}
          <DateField label="Due date" size="sm" weekStart={screen.weekStart} value={due ?? undefined} onchange={(v) => (chosenDue = v ?? '')} />
          <TextField
            label="Estimate"
            hideLabel
            size="sm"
            class="estimate"
            placeholder="Estimate"
            autocomplete="off"
            bind:value={estimateText}
            invalid={estimateBad || undefined}
            onkeydown={(e: KeyboardEvent) => keys(e, false)}
          />
        {/if}
        <Combobox
          label="Topic or area"
          size="sm"
          placeholder="No topic or area"
          options={homes}
          value={project?.id ?? area?.id ?? ''}
          onchange={(v) => (chosenHome = v)}
        />
      {/if}
    </div>

    <div class="foot">
      <small class="hint" role={homeless || needsEstimate || estimateBad || (closedHome && !habit) ? 'note' : undefined}>
        {homeless
          ? 'A note needs a topic or an area: pick one'
          : estimateBad
            ? 'Write the estimate like 45m, 1h 30m or 2h (up to 31 days)'
            : needsEstimate
              ? `${STATUS_NAMES[status]} needs an estimate, or make it Backlog`
          : closedHome && !habit
            ? note
              ? `${closedHome} is closed, and stays closed for a note`
              : `${closedHome} is closed: this reopens it`
          : note
            ? '# label · @ topic or area'
            : habit
              ? 'Makes a habit on this schedule'
              : '!high · #label · @topic or @area · fri · 3pm · daily'}
      </small>
      <span class="actions">
        <Button onclick={close}>Cancel</Button>
        <Button type="submit" variant="primary" shortcut={keyHint('↵')} disabled={!parsed.title.trim() || !spaceId || homeless || (!note && !habit && (needsEstimate || estimateBad))}>Create</Button>
      </span>
    </div>
  </form>
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  .crumb {
    display: flex;
    align-items: center;
    gap: var(--mica-space-1);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-on-surface-variant);
  }

  /* The space's name, not its button's clear edge, sits in the line. */
  .crumb :global(.space) {
    margin: 0 calc(-1 * var(--mica-space-2)) 0 calc(-1 * var(--mica-space-3));
  }

  .num {
    margin-left: auto;
  }

  /* A long title of the card it's linked to shortens, keeping the number in view. */
  .linked {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-2);
  }

  /* The hint beside the buttons where there's room; on a phone it takes a line and the buttons go under it, at the end. */
  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .actions {
    display: flex;
    gap: var(--mica-space-2);
    margin-left: auto;
  }

  .chips :global(.estimate) {
    width: 96px;
  }

  .hint {
    flex: 1 1 16rem;
    color: var(--mica-on-surface-variant);
  }
</style>
