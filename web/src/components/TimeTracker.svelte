<script lang="ts">
  // An issue's time, in its panel: start or stop the timer (starting it
  // stops whatever ran), the entries newest first, time added after the
  // fact, and an entry fixed or removed in place.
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
    stopTimer,
  } from '../lib/time';
  import type { Issue, TimeEntry } from '../lib/types';

  let { screen, issue }: { screen: Screen; issue: Issue } = $props();
  const replica = $derived(screen.session.replica);
  const entries = $derived(screen.timeEntriesOf(issue));
  const running = $derived(screen.running?.issue_id === issue.id ? screen.running : null);
  /** Sub-issues' time, as of the last minute tick. */
  const fromKids = $derived.by(() => {
    const t = screen.timeOf(issue);
    return t ? t.total - t.own : 0;
  });

  /** Ticks every second while this issue's timer runs. */
  let now = $state(Date.now());
  $effect(() => {
    if (!running) return;
    now = Date.now();
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });

  const own = $derived(entries.reduce((sum, e) => sum + durationOf(e, now), 0));

  let all = $state(false);
  const shown = $derived(all ? entries : entries.slice(0, 5));

  /** The add or edit form, while open: `id` is the entry being fixed, null for new time. */
  let form = $state<{ id: string | null } | null>(null);
  let f = $state({ day: '', start: '', end: '', note: '' });
  let problem = $state('');

  $effect(() => {
    void issue.id;
    form = null;
    all = false;
  });

  function toggle() {
    const t = Date.now();
    now = t;
    if (running) stopTimer(replica, t);
    else startTimer(replica, issue.id, t);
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
      addEntry(replica, issue.id, start, end!, t, f.note);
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

  function clock(ms: number): string {
    return new Date(ms).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
  }
</script>

<div class="time">
  <div class="subhead">
    Time
    {#if own || fromKids}
      <span class="sum">
        {formatLength(own)}{#if fromKids}<span class="of"> · {formatLength(own + fromKids)} with sub-issues</span>{/if}
      </span>
    {/if}
  </div>
  <div class="box">
    <div class="row head">
      <button type="button" class="go" class:on={running} onclick={toggle}>
        {#if running}
          <span class="live" aria-hidden="true"></span>
          Stop <span class="clock mono">{formatClock(durationOf(running, now))}</span>
        {:else}
          <svg width="9" height="10" viewBox="0 0 9 10" fill="currentColor" aria-hidden="true"><path d="M1 1v8l7-4z" /></svg>
          Start timer
        {/if}
      </button>
      {#if !form}
        <button type="button" class="link" onclick={openAdd}>Add time</button>
      {/if}
    </div>

    {#if form}
      <form class="form" onsubmit={save} aria-label={form.id ? 'Fix time' : 'Add time'}>
        <div class="fields">
          <input type="date" aria-label="Day" bind:value={f.day} required />
          <input type="time" aria-label="Start" bind:value={f.start} required />
          <span class="to">–</span>
          <input type="time" aria-label="End" bind:value={f.end} required={!form.id || !!replica.timeentries.get(form.id)?.ended_at} />
        </div>
        <input class="note" aria-label="Note" placeholder="What was it for? (optional)" bind:value={f.note} />
        {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
        <div class="actions">
          {#if form.id}
            {@const e = replica.timeentries.get(form.id)}
            {#if e}<button type="button" class="pill danger" onclick={() => remove(e)}>Remove</button>{/if}
          {/if}
          <span class="grow"></span>
          <button type="button" class="pill" onclick={() => (form = null)}>Cancel</button>
          <button type="submit" class="pill save">{form.id ? 'Save' : 'Add'}</button>
        </div>
      </form>
    {/if}

    {#each shown as e (e.id)}
      <button type="button" class="row entry" class:running={e.ended_at === null} onclick={() => openEdit(e)}>
        <span class="when">
          {dayName(e.started_at!)}
          <span class="span">{clock(e.started_at!)}–{e.ended_at === null ? 'now' : clock(e.ended_at)}</span>
        </span>
        <span class="note-text">{e.note}</span>
        <span class="len mono">{formatLength(durationOf(e, now))}</span>
      </button>
    {/each}
    {#if entries.length > 5}
      <button type="button" class="row more" onclick={() => (all = !all)}>
        {all ? 'Show fewer' : `Show all ${entries.length}`}
      </button>
    {/if}
  </div>
</div>

<style>
  .subhead {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    font-size: 13px;
    margin-bottom: 6px;
  }

  .sum {
    margin-left: auto;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }

  .of {
    font-weight: 400;
    color: var(--mica-text-2);
  }

  .box {
    border-radius: var(--mica-radius-xl);
    overflow: hidden;
    background: var(--mica-gray-3);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 34px;
    padding: 0 12px;
    border-bottom: 1px solid var(--mica-line);
    font-size: 13px;
    text-align: left;
  }

  .row:last-child {
    border-bottom: 0;
  }

  .head {
    justify-content: space-between;
    padding: 6px 8px 6px 6px;
  }

  .go {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-radius: 7px;
    font-size: 12px;
    font-weight: 600;
    background: var(--mica-accent);
    color: var(--mica-on-accent);
  }

  .go.on {
    background: var(--mica-raised);
    color: var(--mica-text);
    box-shadow: inset 0 0 0 1px var(--mica-line);
  }

  .live {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--mica-ok);
    animation: pulse 1.6s ease-in-out infinite;
  }

  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }

  .clock,
  .len {
    font-variant-numeric: tabular-nums;
  }

  .link {
    font-size: 12px;
    color: var(--mica-accent);
  }

  .entry {
    cursor: pointer;
  }

  .entry:hover {
    background: var(--mica-gray-5);
  }

  .when {
    flex: none;
    color: var(--mica-text);
  }

  .span {
    color: var(--mica-text-2);
    margin-left: 4px;
  }

  .note-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--mica-text-2);
  }

  .len {
    flex: none;
    color: var(--mica-text);
  }

  .entry.running .len {
    color: var(--mica-ok);
  }

  .more {
    justify-content: center;
    color: var(--mica-text-2);
    font-size: 12px;
  }

  .form {
    display: grid;
    gap: 8px;
    padding: 10px 12px;
    border-bottom: 1px solid var(--mica-line);
  }

  .fields {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .form input {
    font-size: 13px;
    color: var(--mica-text);
    background: var(--mica-raised);
    border: 1px solid var(--mica-line);
    border-radius: var(--mica-radius-sm);
    padding: 4px 6px;
  }

  .note {
    width: 100%;
  }

  .to {
    color: var(--mica-text-2);
  }

  .problem {
    margin: 0;
    font-size: 12px;
    color: var(--urgent);
  }

  .actions {
    display: flex;
    gap: 6px;
  }

  .grow {
    flex: 1;
  }

  .pill {
    font-size: 12px;
    color: var(--mica-text-2);
    padding: 5px 9px;
    border-radius: 7px;
    background: var(--mica-gray-5);
  }

  .pill.save {
    background: var(--mica-accent);
    color: var(--mica-on-accent);
  }

  .pill.danger:hover {
    color: var(--urgent);
  }

  @media (max-width: 760px) {
    .row {
      min-height: 44px;
    }

    .go {
      padding: 9px 14px;
      font-size: 15px;
    }

    .link,
    .pill {
      font-size: 15px;
      padding: 8px 12px;
    }

    /* 16px keeps iOS from zooming in when a field gets focus. */
    .form input {
      font-size: 16px;
      padding: 7px 8px;
    }
  }
</style>
