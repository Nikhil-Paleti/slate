<script lang="ts">
  // What the time spent row in a task's details unfolds: time added by hand,
  // like today from 10 AM to 4 PM, against the estimate, and the entries,
  // newest first, each fixed or removed in place. An agent's entries say
  // which agent.
  import { Badge, Button, DateField, EstimateBar, Icon, ListRow, TextField, TimeField, formatDuration } from 'mica';
  import { untrack } from 'svelte';
  import { titleOf } from '../lib/names';
  import type { Screen } from '../lib/screen.svelte';
  import {
    addEntry,
    durationOf,
    editEntry,
    formatLength,
    localParts,
    removeEntry,
    restoreEntry,
    spanFromForm,
    spanProblem,
  } from '../lib/time';
  import type { Task, TimeEntry } from '../lib/types';

  let {
    screen,
    task,
    adding = false,
    oncancel,
  }: {
    screen: Screen;
    task: Task;
    /** Opens with the form for new time. */
    adding?: boolean;
    oncancel?: () => void;
  } = $props();
  const replica = $derived(screen.session.replica);
  // Each save makes the task a new object. The form closes for another task, not for that.
  const id = $derived(task.id);
  const entries = $derived(screen.timeEntriesOf(task));
  const own = $derived(entries.reduce((sum, e) => sum + durationOf(e), 0));

  let all = $state(false);
  const shown = $derived(all ? entries : entries.slice(0, 5));

  /** The add or edit form, while open: `id` is the entry being fixed, null for new time. */
  let form = $state<{ id: string | null } | null>(null);
  let f = $state({ day: '', start: '', end: '', note: '' });
  let problem = $state('');

  $effect(() => {
    void id;
    form = null;
    all = false;
    if (adding) untrack(openAdd);
  });

  function openAdd() {
    const t = Date.now();
    const [day, end] = localParts(t);
    const [, start] = localParts(t - 30 * 60_000);
    f = { day, start, end, note: '' };
    form = { id: null };
    problem = '';
  }

  function openEdit(e: TimeEntry) {
    const [day, start] = localParts(e.started_at!);
    f = { day, start, end: localParts(e.ended_at ?? e.started_at!)[1], note: e.note };
    form = { id: e.id };
    problem = '';
  }

  function save(ev: SubmitEvent) {
    ev.preventDefault();
    if (!form) return;
    const t = Date.now();
    const [start, end] = spanFromForm(f.day, f.start, f.end);
    const editing = form.id ? replica.timeentries.get(form.id) : undefined;
    const why = spanProblem(start, end, t);
    if (why) {
      problem = why;
      return;
    }
    if (editing) {
      editEntry(replica, editing, { started_at: start, ended_at: end!, note: f.note }, t);
    } else {
      const id = addEntry(replica, task.id, start, end!, t, f.note)!;
      screen.ui.say(`Added ${formatLength(end! - start)}`, () => replica.edit('timeentry', id, { deleted: true }));
    }
    form = null;
  }

  function cancel() {
    form = null;
    oncancel?.();
  }

  function remove(e: TimeEntry) {
    removeEntry(replica, e);
    form = null;
    screen.ui.say(`Removed ${formatLength(durationOf(e))} of time`, () => restoreEntry(replica, e));
  }

  function dayName(ms: number): string {
    const [day] = localParts(ms);
    const [today] = localParts(+screen.now);
    const [yesterday] = localParts(+screen.now - 86_400_000);
    if (day === today) return 'Today';
    if (day === yesterday) return 'Yesterday';
    return new Date(ms).toLocaleDateString([], { month: 'short', day: 'numeric' });
  }

  const CLOCK: Intl.DateTimeFormatOptions = { hour: 'numeric', minute: '2-digit' };

  function clock(ms: number): string {
    return new Date(ms).toLocaleTimeString([], CLOCK);
  }

  /** "2:30 – 4:00 PM": AM or PM once where both ends share it, so the row has room for it. */
  function clockSpan(start: number, end: number): string {
    // Past midnight, formatRange would write out both dates.
    if (localParts(start)[0] !== localParts(end)[0]) return `${clock(start)} – ${clock(end)}`;
    return new Intl.DateTimeFormat([], CLOCK).formatRange(start, end);
  }
</script>

<div class="time">
  {#if task.estimate !== null}
    <EstimateBar
      value={Math.floor(own / 60_000)}
      limit={task.estimate}
      label="Time on {titleOf(task)} against its estimate"
      format={(m) => formatDuration(m)}
    />
  {/if}

  {#if !form}
    <div class="bar"><Button size="sm" onclick={openAdd}>Add time</Button></div>
  {/if}

  {#if form}
    <form class="form" onsubmit={save} aria-label={form.id ? 'Fix time' : 'Add time'}>
      <div class="fields">
        <DateField size="sm" label="Day" showLabel weekStart={screen.weekStart} value={f.day || undefined} max={localParts(+screen.now)[0]} onchange={(v) => (f.day = v ?? '')} />
        <TimeField size="sm" label="Start" showLabel bind:value={() => f.start || undefined, (v) => (f.start = v ?? '')} />
        <TimeField size="sm" label="End" showLabel bind:value={() => f.end || undefined, (v) => (f.end = v ?? '')} />
      </div>
      <TextField size="sm" label="Note" hideLabel placeholder="What was it for? (optional)" bind:value={f.note} />
      {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
      <div class="actions">
        {#if form.id}
          {@const e = replica.timeentries.get(form.id)}
          {#if e}<Button size="sm" variant="danger" onclick={() => remove(e)}>Remove</Button>{/if}
        {/if}
        <span class="grow"></span>
        <Button size="sm" onclick={cancel}>Cancel</Button>
        <Button size="sm" variant="primary" type="submit">{form.id ? 'Save' : 'Add'}</Button>
      </div>
    </form>
  {/if}

  {#if entries.length}
    <ul class="entries">
      {#each shown as e (e.id)}
        <ListRow class="entry" onclick={() => openEdit(e)}>
          {dayName(e.started_at!)}
          <span class="span">{clockSpan(e.started_at!, e.ended_at ?? e.started_at!)}</span>
          {#snippet description()}{e.note}{/snippet}
          {#snippet end()}
            {#if e.agent}
              <Badge variant="soft" color="gray" size="sm">
                {#snippet icon()}<Icon name="bot" size="sm" />{/snippet}
                {e.agent}
              </Badge>
            {/if}
            <span class="len">{formatLength(durationOf(e))}</span>
          {/snippet}
        </ListRow>
      {/each}
    </ul>
  {/if}
  {#if entries.length > 5}
    <Button size="sm" variant="ghost" onclick={() => (all = !all)}>
      {all ? 'Show fewer' : `Show all ${entries.length}`}
    </Button>
  {/if}
</div>

<style>
  .time,
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  /* The day over the two times, so start and end stay side by side in a narrow pane. */
  .fields {
    display: grid;
    grid-template-columns: repeat(2, max-content);
    gap: var(--mica-space-2);
  }

  .fields > :global(:first-child) {
    grid-column: 1 / -1;
  }

  .bar,
  .actions {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
    flex-wrap: wrap;
  }

  .len {
    font-variant-numeric: tabular-nums;
  }

  .entries {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .span {
    color: var(--mica-on-surface-variant);
    margin-left: var(--mica-space-1);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }

  .problem {
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-error);
  }

  .grow {
    flex: 1;
  }
</style>
