<script lang="ts">
  // A task's time, in its panel: start or stop the timer (starting it
  // stops whatever ran), the entries newest first, time added after the
  // fact, and an entry fixed or removed in place. An agent's entries say
  // which agent, and the total says how much of it was theirs.
  import { Badge, Button, DateField, EstimateBar, Icon, ListRow, Subhead, TextField, TimeField, formatDuration } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import {
    addEntry,
    durationOf,
    editEntry,
    formatClock,
    formatLength,
    localParts,
    removeEntry,
    restoreEntry,
    spanFromForm,
    spanProblem,
    startTimer,
    stopTask,
  } from '../lib/time';
  import type { Task, TimeEntry } from '../lib/types';

  let { screen, task }: { screen: Screen; task: Task } = $props();
  const replica = $derived(screen.session.replica);
  const entries = $derived(screen.timeEntriesOf(task));
  const running = $derived(screen.timerOn(task.id));
  /** Subtasks' time, as of the last minute tick. */
  const fromKids = $derived.by(() => {
    const t = screen.timeOf(task);
    return t ? t.total - t.own : 0;
  });

  /** Ticks every second while this task's timer runs. */
  let now = $state(Date.now());
  $effect(() => {
    if (!running) return;
    now = Date.now();
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });

  const own = $derived(entries.reduce((sum, e) => sum + durationOf(e, now), 0));
  /** The part of it on entries agents started or logged. */
  const byAgents = $derived(entries.reduce((sum, e) => sum + (e.agent ? durationOf(e, now) : 0), 0));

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

  function toggle() {
    now = Date.now();
    // Stamped by the server-corrected clock, as every other device reads it.
    const t = replica.clock.now();
    if (running) stopTask(replica, task.id, t);
    else startTimer(replica, task.id, t);
  }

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
    f = { day, start, end: e.ended_at === null ? '' : localParts(e.ended_at)[1], note: e.note };
    form = { id: e.id };
    problem = '';
  }

  function save(ev: SubmitEvent) {
    ev.preventDefault();
    if (!form) return;
    const t = Date.now();
    const [start, end] = spanFromForm(f.day, f.start, f.end);
    const editing = form.id ? replica.timeentries.get(form.id) : undefined;
    const why = !editing && end === null ? 'Pick an end time.' : spanProblem(start, end, t);
    if (why) {
      problem = why;
      return;
    }
    if (editing) {
      editEntry(replica, editing, { started_at: start, ended_at: end ?? undefined, note: f.note }, t);
    } else {
      addEntry(replica, task.id, start, end!, t, f.note);
    }
    form = null;
  }

  function remove(e: TimeEntry) {
    removeEntry(replica, e);
    form = null;
    screen.ui.say(`Removed ${formatLength(durationOf(e, Date.now()))} of time`, () => restoreEntry(replica, e));
  }

  function dayName(ms: number): string {
    const [day] = localParts(ms);
    const [today] = localParts(now);
    const [yesterday] = localParts(now - 86_400_000);
    if (day === today) return 'Today';
    if (day === yesterday) return 'Yesterday';
    return new Date(ms).toLocaleDateString([], { month: 'short', day: 'numeric' });
  }

  const CLOCK: Intl.DateTimeFormatOptions = { hour: 'numeric', minute: '2-digit' };

  function clock(ms: number): string {
    return new Date(ms).toLocaleTimeString([], CLOCK);
  }

  /** "2:30 – 4:00 PM": AM or PM once where both ends share it, so the row has room for it. */
  function clockSpan(start: number, end: number | null): string {
    if (end === null) return `${clock(start)} – now`;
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
      label="Time on {screen.key(task)} against its estimate"
      color="green"
      format={(m) => formatDuration(m)}
    />
  {/if}

  <div class="bar">
    <Button size="sm" variant={running ? 'secondary' : 'primary'} onclick={toggle}>
      {#if running}
        Stop <span class="clock">{formatClock(durationOf(running, now))}</span>
      {:else}
        Start timer
      {/if}
    </Button>
    {#if !form}
      <Button size="sm" variant="ghost" onclick={openAdd}>Add time</Button>
    {/if}
  </div>

  {#if form}
    <form class="form" onsubmit={save} aria-label={form.id ? 'Fix time' : 'Add time'}>
      <div class="fields">
        <DateField size="sm" label="Day" weekStart={screen.weekStart} value={f.day || undefined} max={localParts(now)[0]} onchange={(v) => (f.day = v ?? '')} />
        <TimeField size="sm" label="Start" bind:value={() => f.start || undefined, (v) => (f.start = v ?? '')} />
        <span class="to" aria-hidden="true">–</span>
        <TimeField size="sm" label="End" bind:value={() => f.end || undefined, (v) => (f.end = v ?? '')} />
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
          <span class="span">{clockSpan(e.started_at!, e.ended_at)}</span>
          {#snippet description()}{e.note}{/snippet}
          {#snippet end()}
            {#if e.agent}
              <Badge variant="soft" color="purple" size="sm">
                {#snippet icon()}<Icon name="bot" size="sm" />{/snippet}
                {e.agent}
              </Badge>
            {/if}
            <span class="len" class:running={e.ended_at === null}>{formatLength(durationOf(e, now))}</span>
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

  .bar,
  .fields,
  .actions {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
    flex-wrap: wrap;
  }

  .clock,
  .len {
    font-variant-numeric: tabular-nums;
  }

  .entries {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .span,
  .to {
    color: var(--mica-on-surface-variant);
  }

  .span {
    margin-left: var(--mica-space-1);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }

  .len.running {
    color: var(--mica-ok-text);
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
