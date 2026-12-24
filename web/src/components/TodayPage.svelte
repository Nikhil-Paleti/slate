<script lang="ts">
  // The day: its date and what it adds up to, what's late, what's planned, and
  // what's due with no day. In columns on wide screens, as the lists are. A
  // phone also shows what's under way and what comes next.
  import { Button, DayStrip, EmptyState, Icon, ListColumns, ListGroup, PageHeader, ProgressRing, Subhead, formatDuration, media } from 'mica';
  import { MediaQuery } from 'svelte/reactivity';
  import { keyHint } from '../lib/keyboard.svelte';
  import { askPlan } from '../lib/planning.svelte';
  import { checkIn, tap } from '../lib/habits';
  import type { Screen } from '../lib/screen.svelte';
  import { planFor } from '../lib/actions';
  import { onDay, planSpan } from '../lib/plan';
  import type { Habit, Task } from '../lib/types';
  import { settingsOf } from '../lib/settings';
  import { dayMarks, dayPlan, isEvening, longDate, nextDay, plannedMinutes } from '../lib/today';
  import { today } from '../lib/view';
  import RowArchive from './RowArchive.svelte';
  import PlanTip from './PlanTip.svelte';
  import TaskRow, { rowColumns } from './TaskRow.svelte';
  import { quoted, titleOf } from '../lib/names';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const wide = new MediaQuery(media('xl'));
  const columns = $derived(wide.current && !phone);
  const ui = $derived(screen.ui);
  const now = $derived(today(screen.now));
  /** The day showing; null follows today, so it moves on at midnight. */
  let picked = $state<string | null>(null);
  const day = $derived(picked ?? now);
  const isToday = $derived(day === now);
  const plan = $derived(isToday ? screen.todayPlan : dayPlan(screen.liveTasks, day, screen.now));
  /** Off a phone, a task with no day waits in the Inbox until it has one. */
  const sections = $derived(phone ? plan : plan.filter((s) => s.key !== 'progress' && s.key !== 'next'));
  const marks = $derived(dayMarks(screen.liveTasks));
  /** From his evening on, today's open tasks can move to tomorrow, but for the ones that go on then anyway. */
  const evening = $derived(isToday && isEvening(screen.now, settingsOf(screen.session.replica).evening_at));
  /** The day showing, as a date at noon so time zones can't move it. */
  const dayDate = $derived(new Date(`${day}T12:00:00`));
  /** Today's habits: the ones it asks for, and any already ticked. */
  const habits = $derived(
    screen.habits.filter((h) => {
      const t = screen.habitStats.get(h.id)?.today;
      return t && (t.due || t.count > 0 || t.skipped);
    }),
  );
  const habitsDone = $derived(habits.filter((h) => screen.habitStats.get(h.id)?.today.done).length);

  // A tap ticks; holding a ring (or Shift+Enter) skips the day, or takes the skip back.
  function skip(h: Habit) {
    const skipped = screen.habitStats.get(h.id)?.today.skipped;
    checkIn(screen.session.replica, h, screen.day, { skipped: !skipped });
  }

  /** Plans these tasks for `to`, with an Undo. One that takes several days goes on until then, and stays today's too. */
  function moveAll(tasks: Task[], to: string, name: string) {
    const [one] = tasks;
    const days = planSpan(one!);
    const goesOn = days !== null && days.from < days.to && days.to < to;
    const undo = planFor(screen.session.replica, tasks, to);
    if (tasks.length > 1) ui.say(`Moved ${tasks.length} tasks to ${name}`, undo);
    else ui.say(goesOn ? `${quoted(one!)} goes on until ${name}` : `Moved ${quoted(one!)} to ${name}`, undo);
  }

  /** What the day's estimates add up to, what's late included. */
  const minutes = $derived(isToday ? screen.todayMinutes : plannedMinutes(plan));
  const planned = $derived(minutes ? `${formatDuration(minutes)} planned` : '');

  /** The Inbox, with only the tasks that need a plan. */
  function showUnplanned() {
    ui.showInbox();
    ui.showAs('list');
    screen.filter({ day: ['unplanned'] });
  }
</script>

{#snippet groups()}
  {#each sections as section (section.key)}
    {@const ending = section.tasks.filter((t) => !onDay(planSpan(t), nextDay(now)))}
    <ListGroup title={section.key === 'today' && evening ? 'Still on your plate' : section.name} count={section.tasks.length} collapsible={false}>
      {#snippet actions()}
        {#if section.key === 'late' || (isToday && section.key === 'due')}
          <Button variant="ghost" size="sm" onclick={() => moveAll(section.tasks, now, 'today')}>
            {section.tasks.length === 1 ? 'Move to today' : 'Move all to today'}
          </Button>
        {:else if section.key === 'today' && evening && ending.length}
          <Button variant="ghost" size="sm" onclick={() => moveAll(ending, nextDay(now), 'tomorrow')}>
            {ending.length === 1 ? 'Move to tomorrow' : 'Move all to tomorrow'}
          </Button>
        {/if}
      {/snippet}
      {#each section.tasks as task (task.id)}
        {@const parent = phone ? undefined : screen.parentOf(task)}
        <TaskRow
          {task}
          child={false}
          selected={ui.highlighted === task.id}
          labels={screen.labelsOf(task)}
          home={screen.homeOf(task)?.name}
          progress={screen.progressOf(task)}
          checklist={screen.checklistProgressOf(task)}
          time={screen.timeOf(task)}
          onplan={() => askPlan(task)}
          now={screen.now}
          parent={parent ? titleOf(parent) : null}
          onopenparent={() => parent && (ui.open = parent.id)}
          blockers={phone ? [] : screen.blockersOf(task)}
          onopenblocker={(other) => (ui.open = other.id)}
          related={screen.relatedOf(task)}
          onselect={() => (ui.selected = task.id)}
          onopen={() => (ui.open = task.id)}
          brief
          day
          {columns}
          at={(section.key === 'today' || section.key === 'day') && task.do_on ? task.do_at : null}
        >
          {#snippet putAway()}<RowArchive {screen} {task} />{/snippet}
        </TaskRow>
      {/each}
    </ListGroup>
  {/each}
{/snippet}

<main class="today">
  <PageHeader
    size="lg"
    title={isToday ? 'Today' : longDate(dayDate)}
    description={!screen.session.loaded
      ? screen.session.reload
        ? 'Reload to open slate.'
        : 'Loading your cards…'
      : isToday
        ? [longDate(screen.now), planned].filter(Boolean).join(' · ')
        : planned || (plan.length ? '' : 'Nothing planned')}
  >
    {#snippet actions()}
      {#if !phone}
        <Button size="sm" shortcut={keyHint('C')} onclick={() => (ui.adding = '')}>New card</Button>
      {/if}
    {/snippet}
  </PageHeader>

  <DayStrip
    class="strip"
    label="Day"
    weekStart={screen.weekStart}
    value={day}
    today={now}
    max=""
    marks={(d) => marks.get(d) ?? []}
    onchange={(d) => (picked = d === now ? null : d)}
  />

  {#if columns && sections.length}
    <ListColumns columns={rowColumns(screen, sections.flatMap((s) => s.tasks.map((task) => ({ task }))), true)}>{@render groups()}</ListColumns>
  {:else}
    {@render groups()}
  {/if}

  {#if !sections.length && screen.session.loaded}
    {#if isToday}
      <EmptyState title="Nothing left for today" description="You're all caught up." />
    {:else}
      <EmptyState title="Nothing planned" description="Give a task this day to see it here." />
    {/if}
  {/if}

  {#if isToday && !phone && screen.unplanned.length}
    <PlanTip
      text="{screen.unplanned.length === 1 ? '1 task has' : `${screen.unplanned.length} tasks have`} no estimate or day yet. A task shows here on its day."
      onshow={showUnplanned}
    />
  {/if}

  {#if isToday && habits.length}
    <section class="habits">
      <Subhead title="Habits">
        {#snippet actions()}
          <small class="n">{habitsDone} of {habits.length}</small>
          <Button variant="ghost" size="sm" class="to" onclick={() => ui.showHabits()}>Show all</Button>
        {/snippet}
      </Subhead>
      <div class="rings">
        {#each habits as h (h.id)}
          {@const t = screen.habitStats.get(h.id)!.today}
          <div class="hab">
            <ProgressRing
              class="ring"
              value={t.count}
              max={h.target}
              size={46}
              thickness={5}
              doneStyle="tick"
              toggle={h.target === 1}
              label="{h.name}: {t.done ? 'done' : t.skipped ? 'skipped' : 'tick'}"
              longPressLabel={t.skipped ? 'Take back the skip' : 'Skip today'}
              onpress={() => tap(screen.session.replica, h, screen.day)}
              onlongpress={() => skip(h)}
            >
              {#if t.skipped}
                <Icon name="minus" size={18} />
              {:else if !t.done && h.target > 1 && t.count > 0}
                {t.count}
              {/if}
            </ProgressRing>
            <span class="name">{h.name}</span>
          </div>
        {/each}
      </div>
    </section>
  {/if}
</main>

<style>
  .today {
    flex: 1;
    min-width: 0;
    position: relative;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
    padding-bottom: var(--mica-space-6);
  }

  .today > :global(.strip),
  .today > :global(.mica-list-group),
  .today > :global(.mica-list-columns),
  .today > :global(.tip),
  .habits,
  .today > :global(.mica-button) {
    margin: 0 var(--mica-space-4);
  }

  /* Centered on the Show all button beside it (the actions row stretches by default). */
  .n {
    align-self: center;
    color: var(--mica-on-surface-variant);
  }

  .rings {
    display: flex;
    gap: var(--mica-space-2);
    overflow-x: auto;
    padding: var(--mica-space-1) 0;
    scrollbar-width: none;
  }

  /* A habit's ring and name; the ring is the control. */
  .hab {
    flex: none;
    width: 88px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--mica-space-1);
    color: var(--mica-on-surface-variant);
  }

  .name {
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
