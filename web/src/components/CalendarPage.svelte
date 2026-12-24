<script lang="ts">
  // Planned and due tasks on mica's hour grid, a day, three days or a week
  // at a time. Timed tasks are blocks as tall as their estimate; the rest sit
  // in each day's all-day lane. Opening a block opens the task beside it;
  // dragging it plans it for another day and time, and dragging its bottom
  // edge sets its estimate. A task that takes several days has a block on each. Daily habits and those on set weekdays sit in
  // the all-day lane on their days, filled once done;
  // opening one opens it. The grid opens an hour before the day's first block.
  // The month view lists each day's tasks as chips, timed ones first; a chip
  // opens its task, and picking a day (or its "+N") opens it in the day view. Beside the
  // hour grid, tasks with no day can be dragged onto a day or a time.
  // The Logged switch lays the time he logged over the grid as outlined
  // blocks, so planned and actual sit side by side; opening one opens its task.
  import {
    Button,
    CalendarBlock,
    EmptyState,
    Icon,
    ListGroup,
    MonthGrid,
    PageHeader,
    SegmentedControl,
    TimeGrid,
    ToggleButton,
    type MonthGridItem,
    type Option,
    type TimeGridBlockState,
    type TimeGridSlot,
  } from 'mica';
  import { planAt, setEstimate } from '../lib/actions';
  import {
    calendarHabits,
    calendarTasks,
    calendarTimes,
    endOf,
    firstHour,
    itemId,
    itemSlot,
    rangeLabel,
    stepDate,
    tasksByDay,
    viewDates,
    type CalendarItem,
    type CalendarView,
  } from '../lib/calendar';
  import { THEME } from '../lib/color';
  import { habitOn } from '../lib/habits';
  import { planSpan } from '../lib/plan';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';
  import { clockLabel, compareTasks, daysBetween, isClosed, spanLabel, today } from '../lib/view';
  import TaskRow from './TaskRow.svelte';
  import { quoted } from '../lib/names';

  // On a phone it shows a day or three days, with no list to drag from
  // (dragging onto a small grid is fiddly) and no month.
  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);

  const VIEWS: Option<CalendarView>[] = [
    { value: 'day', label: 'Day' },
    { value: '3day', label: '3 days' },
    { value: 'week', label: 'Week' },
    { value: 'month', label: 'Month' },
  ];
  const PHONE_VIEWS = VIEWS.slice(0, 2);
  /** The phone's own view, a day until he picks three days; the desktop's choice stays as it is. */
  let phoneView = $state<CalendarView>('day');
  const view = $derived(phone ? phoneView : ui.calendarView);

  const now = $derived(today(screen.now));
  /** The day the view is built around. It opens on today each time. */
  let anchor = $state(today(new Date()));
  const dates = $derived(viewDates(view, anchor, screen.weekStart));
  /** The tasks by id, for tracked time: only time on tasks that show here does. */
  const tracked = $derived(new Map(screen.liveTasks.map((t) => [t.id, t])));
  const items = $derived<CalendarItem[]>([
    ...calendarTasks(screen.liveTasks, dates).map((on) => ({ kind: 'task' as const, ...on })),
    ...calendarHabits(screen.habits, dates),
    ...(ui.calendarTracked && !phone ? calendarTimes(screen.session.replica.timeentries.values(), tracked, dates) : []),
  ]);
  const month = $derived(view === 'month');
  const byDay = $derived(month ? tasksByDay(screen.liveTasks, dates) : new Map<string, Task[]>());

  /** A day's chips: its tasks by id and title. */
  function chips(date: string): MonthGridItem[] {
    return (byDay.get(date) ?? []).map((t) => ({ id: t.id, title: t.title || 'Untitled' }));
  }

  /** Open tasks with no plan day: what can be dragged onto the grid. */
  const unplanned = $derived(screen.liveTasks.filter((i) => !isClosed(i) && !i.do_on).sort(compareTasks));
  const showInbox = $derived(!month && !phone && ui.calendarInbox);

  /** What a dragged row carries: the task's id, under slate's own type. */
  const DRAG_TYPE = 'application/x-slate-task';

  function grab(event: DragEvent, id: string) {
    if (!event.dataTransfer) return;
    event.dataTransfer.setData(DRAG_TYPE, id);
    event.dataTransfer.effectAllowed = 'move';
  }

  /** A task dropped from the list: plan it for that day, at the time if dropped on the hours, with an Undo. */
  function drop(slot: TimeGridSlot, event: DragEvent) {
    const task = screen.session.replica.tasks.get(event.dataTransfer?.getData(DRAG_TYPE) ?? '');
    if (!task || task.deleted) return;
    const undo = planAt(screen.session.replica, task, slot.date, slot.start ?? null);
    const day = new Date(`${slot.date}T12:00:00`).toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' });
    ui.say(`Planned ${quoted(task)} for ${day}${slot.start ? `, ${clockLabel(slot.start)}` : ''}`, undo);
  }

  /** ToggleButton's onchange clashes with the button's own type in mica 0.18.1, so the switch binds. */
  function toggleInbox(on: boolean) {
    ui.calendarInbox = on;
    ui.save();
  }

  function toggleTracked(on: boolean) {
    ui.calendarTracked = on;
    ui.save();
  }

  /** A day picked on the month: open it in the day view. */
  function openDay(date: string) {
    anchor = date;
    pick('day');
  }

  /** The open task, or the open habit on each of its days. */
  const selected = $derived(ui.open ?? undefined);

  function pick(to: CalendarView) {
    if (phone) {
      phoneView = to;
      return;
    }
    ui.calendarView = to;
    ui.save();
  }

  /** A block dragged to another day or time: plan it there, with an Undo. Only tasks have times. All of a task's days move together. */
  function move(item: CalendarItem, to: { date: string; start: string }) {
    if (item.kind !== 'task') return;
    const i = item.task;
    const undo = planAt(screen.session.replica, i, to.date, to.start, item.date);
    const span = planSpan(screen.session.replica.tasks.get(i.id)!)!;
    const day =
      span.to > span.from
        ? spanLabel(span)
        : new Date(`${to.date}T12:00:00`).toLocaleDateString('en-US', { weekday: 'short', month: 'short', day: 'numeric' });
    ui.say(`Moved ${quoted(i)} to ${day}, ${clockLabel(to.start)}`, undo);
  }

  /** A block's bottom edge dragged: its length is the task's estimate, or a day's share of it. */
  function resize(item: CalendarItem, minutes: number) {
    if (item.kind !== 'task') return;
    const span = planSpan(item.task);
    const days = span ? daysBetween(span.from, span.to) + 1 : 1;
    setEstimate(screen.session.replica, item.task, minutes * days);
  }

  /** A task, or tracked time, opens its task beside the calendar; a habit opens on the Habits page. */
  function open(item: CalendarItem) {
    if (item.kind === 'task' || item.kind === 'time') {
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
  {:else if item.kind === 'time'}
    <CalendarBlock
      title={item.task.title || 'Untitled'}
      start={item.start}
      end={endOf(item.start, item.minutes)}
      variant="outline"
      short={state.short}
      selected={state.selected}
    >
      {#snippet icon()}<Icon name="clock" size="sm" />{/snippet}
    </CalendarBlock>
  {:else}
    {@const done = habitOn(screen.session.replica, item.habit, item.date).done}
    <CalendarBlock title={item.habit.name} color={THEME} variant={done ? 'filled' : 'outline'} short={state.short}>
      {#snippet icon()}<Icon name={done ? 'check' : 'repeat'} size="sm" />{/snippet}
    </CalendarBlock>
  {/if}
{/snippet}

<main class="calendar">
  <!-- On a phone the tab already says Calendar, so the days shown are the title, kept short. -->
  <PageHeader
    size={phone ? 'md' : 'lg'}
    title={phone ? rangeLabel(dates, view, true) : 'Calendar'}
    description={phone ? undefined : rangeLabel(dates, view)}
  >
    {#snippet actions()}
      {#if !month && !phone}
        <ToggleButton size="sm" label="Logged" bind:pressed={() => ui.calendarTracked, toggleTracked}>
          {#snippet icon()}<Icon name="clock" />{/snippet}
        </ToggleButton>
        <ToggleButton size="sm" label="Not planned" bind:pressed={() => ui.calendarInbox, toggleInbox}>
          {#snippet icon()}<Icon name="list" />{/snippet}
        </ToggleButton>
      {/if}
      <SegmentedControl label="View" size="sm" options={phone ? PHONE_VIEWS : VIEWS} value={view} onchange={pick} />
      <Button size="sm" disabled={dates.includes(now)} onclick={() => (anchor = now)}>Today</Button>
      {#if !month}
      <Button variant="ghost" size="sm" label="Back" onclick={() => (anchor = stepDate(view, anchor, -1, screen.weekStart))}>
        {#snippet icon()}<Icon name="chevron-left" />{/snippet}
      </Button>
      <Button variant="ghost" size="sm" label="Ahead" onclick={() => (anchor = stepDate(view, anchor, 1, screen.weekStart))}>
        {#snippet icon()}<Icon name="chevron-right" />{/snippet}
      </Button>
      {/if}
    {/snippet}
  </PageHeader>

  {#if month}
    <div class="month">
      <MonthGrid
        label="Tasks by day"
        bind:month={anchor}
        items={chips}
        maxItems={4}
        onopen={(item: MonthGridItem) => {
          ui.selected = item.id;
          ui.open = item.id;
        }}
        today={now}
        max=""
        weekStart={screen.weekStart}
        onselect={openDay}
      />
    </div>
  {:else}
    <div class="body">
      <TimeGrid
        class="grid"
        label="Calendar"
        {dates}
        {items}
        id={itemId}
        place={itemSlot}
        title={(item: CalendarItem) => (item.kind === 'habit' ? item.habit.name : item.task.title || 'Untitled')}
        {block}
        {selected}
        onopen={open}
        onmove={move}
        onresize={resize}
        ondropslot={drop}
        canDrop={(event: DragEvent) => !!event.dataTransfer?.types.includes(DRAG_TYPE)}
        today={now}
        now={screen.now}
        scrollTo={firstHour(items)}
      />
      {#if showInbox}
        <aside class="inbox" aria-label="Not planned">
          <ListGroup title="Not planned" count={unplanned.length} collapsible={false}>
            {#each unplanned as task (task.id)}
              <TaskRow
                {task}
                child={false}
                selected={ui.highlighted === task.id}
                labels={screen.labelsOf(task)}
                home={screen.homeOf(task)?.name}
                progress={screen.progressOf(task)}
                checklist={screen.checklistProgressOf(task)}
                now={screen.now}
                onselect={() => (ui.selected = task.id)}
                onopen={() => (ui.open = task.id)}
                brief
                day
                ondragstart={(event) => grab(event, task.id)}
              />
            {/each}
          </ListGroup>
          {#if !unplanned.length && screen.session.loaded}
            <EmptyState title="Nothing left to plan" description="Tasks with no day show up here, to drag onto the calendar." />
          {/if}
        </aside>
      {/if}
    </div>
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
    position: relative;
    overflow-y: auto;
    padding: var(--mica-space-4) var(--mica-space-6) var(--page-end, var(--mica-space-6));
  }

  /* The grid and the list share what's left under the header, each scrolling. */
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  .body :global(.grid) {
    flex: 1;
    min-width: 0;
    min-height: 0;
  }

  .inbox {
    width: 280px;
    flex: none;
    position: relative;
    overflow-y: auto;
    border-left: var(--mica-line-width) solid var(--mica-outline-variant);
    padding: 0 var(--mica-space-2);
  }
</style>
