<script lang="ts">
  // The quick-add box (C): one line that reads "45m fri !high #errand @home" as
  // it's typed, colouring each word it understood, with what it read under it
  // to change. With an estimate and a day it's a task; without both it's
  // saved as a note. Enter creates it; ⌘↵ creates it and keeps the box open
  // for the next one. A closed topic or space can be picked too, after the
  // open ones: a task reopens it, a note doesn't.
  import { keyHint } from '../lib/keyboard.svelte';
  import { Badge, Button, Combobox, DateField, Dialog, PriorityIcon, Select, StatusIcon, TextField } from 'mica';
  import { createHabit } from '../lib/actions';
  import { reopenHome, topicClosed } from '../lib/closing';
  import { scheduleText } from '../lib/habits';
  import { untrack } from 'svelte';
  import { canvasId, placeAt, placeBeside, unplace } from '../lib/canvas';
  import { addLink } from '../lib/links';
  import { createTask, labelColor, parseQuickAdd, tokenMarks } from '../lib/quickadd';
  import type { Screen } from '../lib/screen.svelte';
  import type { Space, Priority, Topic, TaskStatus } from '../lib/types';
  import { PRIORITY_NAMES, PRIORITY_ORDER, STATUS_NAMES, clockLabel, visible } from '../lib/view';
  import EstimateField from './EstimateField.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);

  let text = $state(untrack(() => screen.ui.adding ?? ''));
  let notes = $state('');
  // A board column's + says which status or priority to start with; read it once.
  const preset = untrack(() => screen.ui.addTo);
  untrack(() => {
    screen.ui.addTo = null;
    screen.ui.addingNote = false;
  });
  /** The canvas card Tab was pressed on: the new one goes beside it, linked. */
  const beside = $derived.by(() => {
    const b = preset?.beside;
    const t = b ? replica.tasks.get(b.id) : undefined;
    return b && t && !t.deleted ? { ...b, title: t.title } : null;
  });
  /** What was picked below the title, null for none; undefined follows the line. */
  let picked = $state<{ priority?: Priority; estimate?: number | null; day?: string | null; due?: string | null; home?: string }>(
    untrack(() => ({ priority: preset?.priority })),
  );

  // Adding while looking at a topic puts the task in it.
  const viewTopic = $derived.by(() => {
    const p = ui.topic ? replica.topics.get(ui.topic) : undefined;
    return p && !p.deleted ? p : null;
  });
  // Adding on a space's page puts a task with no topic under that space.
  const viewSpace = $derived.by(() => {
    const i = ui.page === 'space' && ui.space ? replica.spaces.get(ui.space) : undefined;
    return i && !i.deleted ? i : null;
  });
  const labels = $derived(
    [...replica.labels.values()].filter((l) => !l.deleted),
  );
  const topics = $derived(visible(replica.topics.values()));
  const spaces = $derived(screen.spaces);
  const openTopics = $derived(topics.filter((p) => !topicClosed(p, replica)));
  const openSpaces = $derived(spaces.filter((a) => a.state !== 'archived'));
  /** An @name means an open topic or space if one goes by it, else a closed one. */
  const parsed = $derived.by(() => {
    const read = (topics: Topic[], spaces: Space[]) => parseQuickAdd(text, { labels, topics, spaces, today: screen.now });
    const open = read(openTopics, openSpaces);
    return open.topic || open.space ? open : read(topics, spaces);
  });
  /** A repeat in the line makes a habit instead of a task. */
  const habit = $derived(parsed.repeat !== null);

  const priority = $derived<Priority>(picked.priority ?? parsed.priority ?? 0);
  const estimate = $derived(picked.estimate !== undefined ? picked.estimate : parsed.estimate);
  const day = $derived(picked.day !== undefined ? picked.day : parsed.doOn);
  const due = $derived(picked.due !== undefined ? picked.due : parsed.due);
  /** Null for a note: a task needs an estimate and a day, but for one that's over already. */
  const status = $derived.by<TaskStatus | null>(() => {
    const start = preset?.status ?? 'todo';
    return (estimate && day) || start === 'done' || start === 'canceled' ? start : null;
  });
  const note = $derived(!habit && status === null);
  const kindName = $derived(habit ? 'habit' : note ? 'note' : 'task');

  const topic = $derived(
    picked.home !== undefined
      ? (topics.find((p) => p.id === picked.home) ?? null)
      : (parsed.topic ?? (!parsed.space ? viewTopic : null)),
  );
  /** The space it goes right in, with no topic. */
  const space = $derived(
    topic
      ? null
      : picked.home !== undefined
        ? (spaces.find((a) => a.id === picked.home) ?? null)
        : (parsed.space ?? viewSpace),
  );
  /** The closed topic or space it goes in, by name. */
  const closedHome = $derived(
    topic && topicClosed(topic, replica) ? topic.name : space?.state === 'archived' ? space.name : null,
  );
  /** Topics, then spaces for what fits no topic, then the closed ones. */
  const homes = $derived([
    { value: '', label: 'No topic or space' },
    ...openTopics.map((p) => ({ value: p.id, label: p.name })),
    ...openSpaces.map((a) => ({ value: a.id, label: a.name, hint: 'Space' })),
    ...topics.filter((p) => !openTopics.includes(p)).map((p) => ({ value: p.id, label: p.name, hint: 'Closed' })),
    ...spaces.filter((a) => !openSpaces.includes(a)).map((a) => ({ value: a.id, label: a.name, hint: 'Closed space' })),
  ]);
  const priorities = PRIORITY_ORDER.map((p) => ({ value: p, label: PRIORITY_NAMES[p] }));
  const hint = $derived.by(() => {
    if (habit) return 'It repeats, so it’s a habit.';
    if (closedHome) return note ? `${closedHome} is closed, and stays closed for a note.` : `${closedHome} is closed: this reopens it.`;
    if (!note) return day ? 'It shows on Today that day.' : '';
    if (estimate) return 'Pick a day too, and it’s a task.';
    if (day) return 'Add an estimate too, and it’s a task.';
    return 'With an estimate and a day, it’s a task. Try typing 45m fri.';
  });
  const uid = $props.id();
  const titleId = `${uid}-title`;
  const focusTitle = () => document.getElementById(titleId)?.focus();

  function close() {
    ui.adding = null;
  }

  /** Empties the box for the next one, which goes in the same place. */
  function next() {
    text = '';
    notes = '';
    picked = { priority: picked.priority, home: picked.home };
    focusTitle();
  }

  /** Creates it; `again` keeps the box open, empty, for the next one. */
  function create(again = false) {
    if (habit) return makeHabit(again);
    const id = createTask(
      replica,
      { ...parsed, priority, estimate, doOn: day, due },
      { status, notes, topicId: topic?.id, spaceId: space?.id },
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
    ui.say(`${note ? 'Saved as a note:' : 'Added'} “${title}”${also}${hidden ? '. The filters on this page hide it.' : ''}`, () => undo.forEach((f) => f()));
    if (again) next();
    else close();
  }

  /** Makes the habit the line describes, on its schedule, starting today. */
  function makeHabit(again: boolean) {
    const name = parsed.title.trim();
    const id = parsed.repeat ? createHabit(replica, name, parsed.repeat, 1, screen.day, [...replica.habits.values()]) : null;
    if (!id) return focusTitle();
    ui.say(`Added habit “${name}”`, () => replica.edit('habit', id, { deleted: true }));
    if (again) next();
    else close();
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
  title={`New ${kindName}`}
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
      New {kindName}
      {#if space}<span class="space">in {space.name}</span>{/if}
      {#if beside}<span class="linked">linked to {beside.title}</span>{/if}
    </div>

    <TextField
      id={titleId}
      label="Title"
      hideLabel
      size="lg"
      placeholder="What is it?"
      autocomplete="off"
      spellcheck="false"
      autofocus
      bind:value={text}
      highlight={tokenMarks(text, parsed.tokens)}
      onkeydown={(e: KeyboardEvent) => keys(e, true)}
    />

    <TextField
      label="Description"
      hideLabel
      multiline
      rows={2}
      placeholder="Description, in Markdown"
      bind:value={notes}
      onkeydown={(e: KeyboardEvent) => keys(e, false)}
    />

    <div class="chips">
      {#if habit && parsed.repeat}
        <Badge variant="outline">{scheduleText({ schedule: parsed.repeat, target: 1 })}</Badge>
      {:else}
        <EstimateField class="estimate" clearable value={estimate} onchange={(m) => (picked.estimate = m)} />
        <DateField label="Day" placeholder="Day" size="sm" weekStart={screen.weekStart} value={day ?? undefined} onchange={(v) => (picked.day = v ?? null)} />
        {#if day && parsed.doAt}<Badge variant="outline">{clockLabel(parsed.doAt)}</Badge>{/if}
        {#if !note || priority}
          <Select label="Priority" size="sm" options={priorities} value={priority} onchange={(v) => (picked.priority = v)}>
            {#snippet icon(o)}<PriorityIcon priority={o.value} label="" />{/snippet}
          </Select>
        {/if}
        {#if !note || due}
          <DateField label="Due date" placeholder="Due date" size="sm" weekStart={screen.weekStart} value={due ?? undefined} onchange={(v) => (picked.due = v ?? null)} />
        {/if}
        <Combobox
          label="Topic or space"
          size="sm"
          placeholder="No topic or space"
          options={homes}
          value={topic?.id ?? space?.id ?? ''}
          onchange={(v) => (picked.home = v)}
        />
        {#if status && status !== 'todo'}
          <Badge variant="outline">
            {#snippet icon()}<StatusIcon {status} label="" />{/snippet}
            {STATUS_NAMES[status]}
          </Badge>
        {/if}
        {#each parsed.labels as label (label.id)}<Badge color={label.color || 'gray'}>{label.name}</Badge>{/each}
        {#each parsed.newLabels as name (name)}<Badge variant="outline" color={labelColor(name)}>+ {name}</Badge>{/each}
      {/if}
    </div>

    <div class="foot">
      <small class="hint" role="status">{hint}</small>
      <span class="actions">
        <Button onclick={close}>Cancel</Button>
        <Button type="submit" variant="primary" shortcut={keyHint('↵')} disabled={!parsed.title.trim()}>{note ? 'Save note' : `Add ${kindName}`}</Button>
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

  /* A long title of the card it's linked to shortens. */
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
    width: 136px;
  }

  .hint {
    flex: 1 1 16rem;
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-on-surface-variant);
  }
</style>
