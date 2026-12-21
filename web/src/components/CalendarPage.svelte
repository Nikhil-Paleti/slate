<script lang="ts">
  // Planned and due tasks on mica's hour grid, a day, three days or a week
  // at a time. Timed tasks are blocks as tall as their estimate; the rest sit
  // in each day's all-day lane. Opening a block opens the task beside it.
  import { Button, Icon, PageHeader, SegmentedControl, TimeGrid, type Option } from 'mica';
  import { calendarTasks, rangeLabel, slotOf, stepDate, viewDates, type CalendarView } from '../lib/calendar';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';
  import { today } from '../lib/view';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);

  const VIEWS: Option<CalendarView>[] = [
    { value: 'day', label: 'Day' },
    { value: '3day', label: '3 days' },
    { value: 'week', label: 'Week' },
  ];

  const now = $derived(today(screen.now));
  /** The day the view is built around. It opens on today each time. */
  let anchor = $state(today(new Date()));
  const dates = $derived(viewDates(ui.calendarView, anchor));
  const tasks = $derived(calendarTasks(screen.spaceTasks, dates));

  function pick(view: CalendarView) {
    ui.calendarView = view;
    ui.save();
  }

  function open(i: Task) {
    ui.selected = i.id;
    ui.open = i.id;
  }
</script>

<main class="calendar">
  <PageHeader size="lg" title="Calendar" description={rangeLabel(dates)}>
    {#snippet actions()}
      <SegmentedControl label="View" size="sm" options={VIEWS} value={ui.calendarView} onchange={pick} />
      <Button size="sm" disabled={dates.includes(now)} onclick={() => (anchor = now)}>Today</Button>
      <Button variant="ghost" size="sm" label="Back" onclick={() => (anchor = stepDate(ui.calendarView, anchor, -1))}>
        {#snippet icon()}<Icon name="chevron-left" size="sm" />{/snippet}
      </Button>
      <Button variant="ghost" size="sm" label="Ahead" onclick={() => (anchor = stepDate(ui.calendarView, anchor, 1))}>
        {#snippet icon()}<Icon name="chevron-right" size="sm" />{/snippet}
      </Button>
    {/snippet}
  </PageHeader>

  <TimeGrid
    class="grid"
    label="Calendar"
    {dates}
    items={tasks}
    id={(i: Task) => i.id}
    place={(i: Task) => slotOf(i)!}
    title={(i: Task) => i.title || 'Untitled'}
    selected={ui.open ?? undefined}
    onopen={open}
    today={now}
    now={screen.now}
  />
</main>

<style>
  .calendar {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  /* The grid scrolls inside what's left under the header. */
  .calendar :global(.grid) {
    flex: 1;
    min-height: 0;
  }
</style>
