<script lang="ts">
  // A task's time on its open card: time added by hand, like today from
  // 10 AM to 4 PM, against the estimate, and the entries, newest first, each
  // fixed or removed in place. An agent's entries say which agent, and the
  // total says how much of it was theirs.
  import { Badge, Button, DateField, EstimateBar, Icon, ListRow, Subhead, TextField, TimeField, formatDuration } from 'mica';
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

  let { screen, task }: { screen: Screen; task: Task } = $props();
  const replica = $derived(screen.session.replica);
  const entries = $derived(screen.timeEntriesOf(task));
  /** Subtasks' time, as of the last minute tick. */
  const fromKids = $derived.by(() => {
    const t = screen.timeOf(task);
    return t ? t.total - t.own : 0;
  });

  const lengthOf = (e: TimeEntry) => durationOf(e, e.started_at ?? 0);
  const own = $derived(entries.reduce((sum, e) => sum + lengthOf(e), 0));
  /** The part of it on entries agents added. */
  const byAgents = $derived(entries.reduce((sum, e) => sum + (e.agent ? lengthOf(e) : 0), 0));

  let all = $state(false);
  const shown = $derived(all ? entries : entries.slice(0, 5));

  /** The add or edit form, while open: `id` is the entry being fixed, null for new time. */
  let form = $state<{ id: string | null } | null>(null);
  let f = $state({ day: '', start: '', end: '', note: '' });
  let problem = $state('');

  $effect(() => {
    void task.id;
    form = null;
    all = false;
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
    const why = end === null ? 'Pick an end time.' : spanProblem(start, end, t);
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

  function remove(e: TimeEntry) {
    removeEntry(replica, e);
    form = null;
    screen.ui.say(`Removed ${formatLength(lengthOf(e))} of time`, () => restoreEntry(replica, e));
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
  <Subhead title="Time" level={3}>
    {#snippet actions()}
      {#if own || fromKids}
        <span class="sum">
          {formatLength(own)}{#if byAgents}<span class="of">{' · '}{formatLength(byAgents)} by agents</span>{/if}{#if fromKids}<span class="of">{' · '}{formatLength(own + fromKids)} with subtasks</span>{/if}
        </span>
      {/if}
    {/snippet}
  </Subhead>

  {#if task.estimate !== null}
    <EstimateBar
      value={Math.floor((own + fromKids) / 60_000)}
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
        <Button size="sm" onclick={() => (form = null)}>Cancel</Button>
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
            <span class="len">{formatLength(lengthOf(e))}</span>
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

  .sum {
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    font-weight: var(--mica-weight-medium);
    font-variant-numeric: tabular-nums;
  }

  .of {
    font-weight: var(--mica-weight-regular);
    color: var(--mica-on-surface-variant);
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
