<script lang="ts">
  // Planned and due tasks on mica's hour grid, a day, three days or a week
  // at a time. Timed tasks are blocks as tall as their estimate; the rest sit
  // in each day's all-day lane. Opening a block opens the task beside it;
  // dragging it plans it for another day and time, and dragging its bottom
  // edge sets its estimate. Daily habits and those on set weekdays sit in
  // the all-day lane on their days, in their own color, filled once done;
  // opening one opens it. The grid opens an hour before the day's first block.
  // The month view shades each day by how many tasks sit on it, against the
  // month's busiest day; picking a day opens it in the day view.
  import { Button, CalendarBlock, Icon, MonthGrid, PageHeader, SegmentedControl, TimeGrid, type GridDay, type Option, type TimeGridBlockState } from 'mica';
  import { planAt, setEstimate } from '../lib/actions';
  import {
    calendarHabits,
    calendarTasks,
    endOf,
    firstHour,
    itemId,
    itemSlot,
    rangeLabel,
    stepDate,
    taskCounts,
    viewDates,
    type CalendarItem,
    type CalendarView,
  } from '../lib/calendar';
  import { habitHue, habitOn } from '../lib/habits';
  import type { Screen } from '../lib/screen.svelte';
  import { clockLabel, today } from '../lib/view';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);

  const VIEWS: Option<CalendarView>[] = [
    { value: 'day', label: 'Day' },
    { value: '3day', label: '3 days' },
    { value: 'week', label: 'Week' },
    { value: 'month', label: 'Month' },
  ];

  const now = $derived(today(screen.now));
  /** The day the view is built around. It opens on today each time. */
  let anchor = $state(today(new Date()));
  const dates = $derived(viewDates(ui.calendarView, anchor, screen.weekStart));
  const items = $derived<CalendarItem[]>([
    ...calendarTasks(screen.spaceTasks, dates).map((task) => ({ kind: 'task' as const, task })),
    ...calendarHabits(screen.habits, dates),
  ]);
  const month = $derived(ui.calendarView === 'month');
  const counts = $derived(month ? taskCounts(screen.spaceTasks, dates) : new Map<string, number>());
  const busiest = $derived(Math.max(1, ...counts.values()));

  function load(date: string): number {
    return (counts.get(date) ?? 0) / busiest;
  }

  function describe(d: GridDay): string {
    const n = counts.get(d.date) ?? 0;
    const name = new Date(`${d.date}T12:00:00`).toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' });
    return `${d.today ? 'Today, ' : ''}${name}: ${n === 0 ? 'nothing planned' : n === 1 ? '1 task' : `${n} tasks`}`;
  }

  /** A day picked on the month: open it in the day view. */
  function openDay(date: string) {
    anchor = date;
    pick('day');
  }

  /** The open task, or the open habit on each of its days. */
  const selected = $derived(ui.open ?? undefined);

  function pick(view: CalendarView) {
    ui.calendarView = view;
    ui.save();
  }

  /** A block dragged to another day or time: plan it there, with an Undo. Only tasks have times. */
  function move(item: CalendarItem, to: { date: string; start: string }) {
    if (item.kind !== 'task') return;
    const i = item.task;
    const undo = planAt(screen.session.replica, i, to.date, to.start);
    const day = new Date(`${to.date}T12:00:00`).toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' });
    ui.say(`Moved ${screen.key(i)} to ${day}, ${clockLabel(to.start)}`, undo);
  }

  /** A block's bottom edge dragged: its length is the task's estimate. */
  function resize(item: CalendarItem, minutes: number) {
    if (item.kind === 'task') setEstimate(screen.session.replica, item.task, minutes);
  }

  /** A task opens beside the calendar; a habit opens on the Habits page. */
  function open(item: CalendarItem) {
    if (item.kind === 'task') {
      ui.selected = item.task.id;
      ui.open = item.task.id;
    } else {
      ui.showHabits();
      ui.habit = item.habit.id;
    }
  }
</script>

{#snippet block(item: CalendarItem, state: TimeGridBlockState)}
  {#if item.kind === 'task'}
    <CalendarBlock
      title={item.task.title || 'Untitled'}
      start={state.allDay ? undefined : state.slot.start}
      end={state.allDay || !state.slot.start ? undefined : endOf(state.slot.start, state.slot.minutes ?? 30)}
      overdue={!!item.task.due && item.task.due < now}
      short={state.short}
      selected={state.selected}
    />
  {:else}
    {@const done = habitOn(screen.session.replica, item.habit, item.date).done}
    <CalendarBlock title={item.habit.name} color={habitHue(item.habit)} variant={done ? 'filled' : 'outline'} short={state.short}>
      {#snippet icon()}<Icon name={done ? 'check' : 'repeat'} size="sm" />{/snippet}
    </CalendarBlock>
  {/if}
{/snippet}

<main class="calendar">
  <PageHeader size="lg" title="Calendar" description={rangeLabel(dates, ui.calendarView)}>
    {#snippet actions()}
      <SegmentedControl label="View" size="sm" options={VIEWS} value={ui.calendarView} onchange={pick} />
      <Button size="sm" disabled={dates.includes(now)} onclick={() => (anchor = now)}>Today</Button>
      {#if !month}
      <Button variant="ghost" size="sm" label="Back" onclick={() => (anchor = stepDate(ui.calendarView, anchor, -1, screen.weekStart))}>
        {#snippet icon()}<Icon name="chevron-left" size="sm" />{/snippet}
      </Button>
      <Button variant="ghost" size="sm" label="Ahead" onclick={() => (anchor = stepDate(ui.calendarView, anchor, 1, screen.weekStart))}>
        {#snippet icon()}<Icon name="chevron-right" size="sm" />{/snippet}
      </Button>
      {/if}
    {/snippet}
  </PageHeader>

  {#if month}
    <div class="month">
      <MonthGrid
        label="Tasks by day"
        bind:month={anchor}
        day={load}
        today={now}
        max=""
        weekStart={screen.weekStart}
        describeDay={describe}
        onselect={openDay}
      />
    </div>
  {:else}
  <TimeGrid
    class="grid"
    label="Calendar"
    {dates}
    {items}
    id={itemId}
    place={itemSlot}
    title={(item: CalendarItem) => (item.kind === 'task' ? item.task.title || 'Untitled' : item.habit.name)}
    {block}
    {selected}
    onopen={open}
    onmove={move}
    onresize={resize}
    today={now}
    now={screen.now}
    scrollTo={firstHour(items)}
  />
  {/if}
</main>

<style>
  .calendar {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  .month {
    overflow-y: auto;
    padding: var(--mica-space-4) var(--mica-space-6) var(--page-end, var(--mica-space-6));
  }

  /* The grid scrolls inside what's left under the header. */
  .calendar :global(.grid) {
    flex: 1;
    min-height: 0;
  }
</style>
