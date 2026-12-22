<script lang="ts">
  // The iPhone's first screen: the day's date, the week against his hours,
  // what's late or due, what's under way, and what comes next, in the space
  // showing.
  import { Button, DayStrip, EmptyState, Icon, ListGroup, PageHeader, ProgressRing, Subhead } from 'mica';
  import { checkIn, habitHue, tap } from '../lib/habits';
  import type { Screen } from '../lib/screen.svelte';
  import { planFor } from '../lib/actions';
  import type { Habit, Task } from '../lib/types';
  import { toggleTimer } from '../lib/time';
  import { settingsOf } from '../lib/settings';
  import { dayMarks, dayPlan, isEvening, longDate, nextDay } from '../lib/today';
  import { today } from '../lib/view';
  import RowArchive from './RowArchive.svelte';
  import TaskRow from './TaskRow.svelte';
  import WeekMeter from './WeekMeter.svelte';

  /** `week`: show the week against his hours (the desktop sidebar has its own). */
  let { screen, week = true }: { screen: Screen; week?: boolean } = $props();
  const ui = $derived(screen.ui);
  const now = $derived(today(screen.now));
  /** The day showing; null follows today, so it moves on at midnight. */
  let picked = $state<string | null>(null);
  const day = $derived(picked ?? now);
  const isToday = $derived(day === now);
  const sections = $derived(dayPlan(screen.spaceTasks, day, screen.now));
  const marks = $derived(dayMarks(screen.spaceTasks));
  /** From his evening on, today's open tasks can move to tomorrow. */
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
  /** The spaces whose week shows: the one showing, or all of them added up under All. */
  const weekSpaces = $derived(
    screen.space === 'all' ? screen.spaces.map((s) => s.id) : screen.space ? [screen.space] : [],
  );
  const habitsDone = $derived(habits.filter((h) => screen.habitStats.get(h.id)?.today.done).length);

  // A tap ticks; holding a ring (or Shift+Enter) skips the day, or takes the skip back.
  function skip(h: Habit) {
    const skipped = screen.habitStats.get(h.id)?.today.skipped;
    checkIn(screen.session.replica, h, screen.day, { skipped: !skipped });
  }

  /** Plans these tasks for `to`, with an Undo. */
  function moveAll(tasks: Task[], to: string, name: string) {
    const undo = planFor(screen.session.replica, tasks, to);
    ui.say(tasks.length === 1 ? `Moved ${screen.key(tasks[0]!)} to ${name}` : `Moved ${tasks.length} tasks to ${name}`, undo);
  }

  // Each section shows its own count, so the header keeps to one short line that fits a phone.
  const planned = $derived(sections.find((s) => s.key === 'day')?.tasks.length ?? 0);
</script>

<main class="today">
  <PageHeader
    size="lg"
    title={isToday ? 'Today' : longDate(dayDate)}
    description={!screen.session.loaded
      ? screen.session.reload
        ? 'Reload to open slate.'
        : 'Loading your tasks…'
      : isToday
        ? longDate(screen.now)
        : planned
          ? `${planned} planned`
          : 'Nothing planned'}
  />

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

  {#each sections as section (section.key)}
    <ListGroup title={section.key === 'today' && evening ? 'Still on your plate' : section.name} count={section.tasks.length} collapsible={false}>
      {#snippet actions()}
        {#if section.key === 'overdue' || section.key === 'earlier'}
          <Button variant="ghost" size="sm" onclick={() => moveAll(section.tasks, now, 'today')}>
            {section.tasks.length === 1 ? 'Move to today' : 'Move all to today'}
          </Button>
        {:else if section.key === 'today' && evening}
          <Button variant="ghost" size="sm" onclick={() => moveAll(section.tasks, nextDay(now), 'tomorrow')}>
            {section.tasks.length === 1 ? 'Move to tomorrow' : 'Move all to tomorrow'}
          </Button>
        {/if}
      {/snippet}
      {#each section.tasks as task (task.id)}
        <TaskRow
          {task}
          key={screen.key(task)}
          child={false}
          selected={ui.selected === task.id}
          labels={screen.labelsOf(task)}
          project={screen.projectOf(task)}
          progress={screen.progressOf(task)}
          checklist={screen.checklistProgressOf(task)}
          time={screen.timeOf(task)}
          running={screen.timerOn(task.id) !== null}
          ontimer={() => toggleTimer(screen.session.replica, task.id, screen.session.replica.clock.now())}
          mark={screen.markOf(task)}
          showSpace={screen.space === 'all'}
          now={screen.now}
          onselect={() => (ui.selected = task.id)}
          onopen={() => (ui.open = task.id)}
          brief
          day
          at={(section.key === 'today' || section.key === 'day') && task.do_on ? task.do_at : null}
        >
          {#snippet putAway()}<RowArchive {screen} {task} />{/snippet}
        </TaskRow>
      {/each}
    </ListGroup>
  {:else}
    {#if screen.session.loaded}
      {#if isToday}
        <EmptyState title="Nothing left for today" description="You're all caught up." />
      {:else}
        <EmptyState title="Nothing planned" description="Set a task's Do on day to plan it here." />
      {/if}
    {/if}
  {/each}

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
              color={habitHue(h)}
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

  {#if screen.counts.agents}
    <Button onclick={() => ui.showView('agents')}>
      {#snippet icon()}<Icon name="bot" />{/snippet}
      {screen.counts.agents === 1 ? '1 task' : `${screen.counts.agents} tasks`} changed by agents
    </Button>
  {/if}

  {#if week && weekSpaces.length}
    <section class="weeks">
      <Subhead title="This week" />
      <WeekMeter {screen} spaceIds={weekSpaces} label={screen.space === 'all' ? 'All spaces' : screen.spaceName} />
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
  .weeks,
  .habits,
  .today > :global(.mica-button) {
    margin: 0 var(--mica-space-4);
  }

  .weeks {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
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
