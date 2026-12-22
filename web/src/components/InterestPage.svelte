<script lang="ts">
  // One interest's own page: its name and why it matters at the top, with
  // Interests to go back to the list, then one line with its state and this
  // week's hours against its budget, and its habits. Its open tasks come next,
  // grouped by project, loose ones last, in the task list's columns on wide
  // screens (or its notes, grouped the same, behind the Tasks / Notes switch), so they fill the
  // first screen. The week's meter, the last 8 weeks and its description sit
  // below them. Its menu edits, closes and deletes it.
  import { canvasId } from '../lib/canvas';
  import { keyHint } from '../lib/keyboard.svelte';
  import { Badge, Button, EmptyState, Icon, IconChip, ListColumns, ListGroup, Menu, PageHeader, SegmentedControl, Sparkbars, iconPath, media, type MenuItem, type Option } from 'mica';
  import { MediaQuery } from 'svelte/reactivity';
  import { habitHue, scheduleText } from '../lib/habits';
  import { STATE_NAMES, budgetIn, editInterest, hoursText, interestHue, taskGroups } from '../lib/interests';
  import { toggleTimer } from '../lib/time';
  import CanvasView from './CanvasView.svelte';
  import Description from './Description.svelte';
  import InterestDialog from './InterestDialog.svelte';
  import InterestWeek from './InterestWeek.svelte';
  import ArchivedList from './ArchivedList.svelte';
  import ClosedList from './ClosedList.svelte';
  import NoteList from './NoteList.svelte';
  import RowArchive from './RowArchive.svelte';
  import TaskRow, { rowColumns } from './TaskRow.svelte';
  import type { Screen } from '../lib/screen.svelte';
  import { topicAreas } from '../lib/areas';
  import { areaMenu, bringAreaBack, topicMenu } from '../lib/topic-menus';
  import type { Interest, Project } from '../lib/types';
  import AreaIcon from './AreaIcon.svelte';

  let { screen, interest, phone = false }: { screen: Screen; interest: Interest; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const f = $derived(screen.interestFacts.get(interest.id));
  // The canvas needs room to drag cards about, so the phone keeps to the lists.
  const TABS = $derived<Option<'tasks' | 'notes' | 'canvas'>[]>([
    { value: 'tasks', label: 'Tasks' },
    { value: 'notes', label: 'Notes' },
    ...(phone ? [] : [{ value: 'canvas' as const, label: 'Canvas', hint: keyHint('V') }]),
  ]);
  const notes = $derived(ui.pageTab === 'notes');
  /** The interest's canvas: its own tasks and notes as cards, in place of the lists and the week. */
  const canvas = $derived(ui.pageTab === 'canvas' && !phone);
  const groups = $derived(f ? taskGroups(f) : []);
  /** Its closed projects and archived work, folded at the foot of the page. */
  const archived = $derived(screen.archivedOfInterest(interest.id));
  const budget = $derived(budgetIn(interest, screen.space ?? 'all'));
  /** The week in one line: "2h of 4h this week", or "2h this week" with no budget. */
  const weekLine = $derived(
    budget ? `${hoursText(f?.weekMs ?? 0)} of ${hoursText(budget)} this week` : `${hoursText(f?.weekMs ?? 0)} this week`,
  );
  /** Wide screens line the tasks up in the same columns as the task list. */
  const wide = new MediaQuery(media('xl'));
  const columns = $derived(wide.current && !phone);
  // Grouped by project, so each row's project already shows in its group.
  const shownColumns = $derived(
    rowColumns(
      screen,
      groups.flatMap((g) => g.tasks.map((task) => ({ task }))),
      false,
    ),
  );
  /** Tidies the interest's canvas into rows, frame by frame, with Undo. */
  function tidy() {
    ui.arrangeAsk = canvasId(interest.id);
  }

  /** Quick-add, under this interest (or in a project's group, in that project). */
  function newTask() {
    ui.addTo = null;
    ui.adding = '';
  }

  /** Quick-add as a note, under this interest. */
  function newNote() {
    ui.addTo = null;
    ui.newNote();
  }

  /** The other areas a topic here is in, by name. */
  const others = (p: Project) =>
    topicAreas(p, screen.session.replica)
      .filter((a) => a.id !== interest.id && a.state !== 'archived')
      .map((a) => a.name)
      .join(' and ');
</script>

{#snippet more(name: string, items: MenuItem[])}
  <Menu label="Actions for {name}" {items} align="end">
    {#snippet trigger(props)}
      <Button {...props as object} variant="ghost" size="sm" label="More for {name}">
        {#snippet icon()}<Icon name="more" />{/snippet}
      </Button>
    {/snippet}
  </Menu>
{/snippet}

{#snippet topicActions(p: Project)}
  {#if others(p)}<span class="also">Also in {others(p)}</span>{/if}
  <Button variant="ghost" size="sm" label="Open {p.name}" onclick={() => ui.showProject(p.id)}>Open</Button>
  {@render more(p.name, topicMenu(screen, p))}
{/snippet}

<main class="interest-page" data-interest={interest.id}>
  <PageHeader
    title={interest.name}
    description={interest.why || undefined}
    breadcrumb={[{ label: 'Areas', onclick: () => ui.showInterests() }]}
  >
    {#snippet icon()}
      <!-- The header's icon slot is one line high: the glyph in its hue, as in the sidebar, not a tile that spills under the title. -->
      <AreaIcon area={interest} size="xl" />
    {/snippet}
    {#snippet actions()}
      {#if interest.state === 'archived'}
        <Button size="sm" variant="ghost" onclick={() => bringAreaBack(screen, interest)}>Reopen</Button>
      {/if}
      <SegmentedControl label="Show" size="sm" options={TABS} value={phone && !notes ? 'tasks' : ui.pageTab} onchange={(tab) => (phone ? ui.showNotes(tab === 'notes') : (ui.pageTab = tab))} />
      {#if canvas}<Button size="sm" variant="ghost" onclick={tidy}>Arrange</Button>{/if}
      {#if !phone}
        {#if notes}
          <Button size="sm" shortcut={keyHint('C')} onclick={newNote}>New note</Button>
        {:else}
          <Button size="sm" shortcut={keyHint('C')} onclick={newTask}>New task</Button>
        {/if}
      {/if}
      {@render more(interest.name, areaMenu(screen, interest))}
    {/snippet}
    {#snippet below()}
      <p class="summary">
        <Badge variant="outline" size="sm" color={interest.state === 'active' ? 'green' : 'gray'}>{STATE_NAMES[interest.state]}</Badge>
        <span>{weekLine}</span>
        {#if f?.quietDays}<span class="quiet">Nothing in {f.quietDays} days</span>{/if}
      </p>
      {#if f?.habits.length}
        <div class="habits" aria-label="Habits">
          {#each f.habits as h (h.id)}
            {@const hIcon = h.icon && iconPath(h.icon) ? h.icon : undefined}
            <Button variant="ghost" size="sm" title={scheduleText(h)} onclick={() => (ui.showHabits(), (ui.habit = h.id))}>
              {#snippet icon()}
                <IconChip icon={hIcon} color={habitHue(h)} size="xs">
                  {#if !hIcon}{h.name.trim().slice(0, 1).toUpperCase()}{/if}
                </IconChip>
              {/snippet}
              {h.name}
            </Button>
          {/each}
        </div>
      {/if}
    {/snippet}
  </PageHeader>
  {#if canvas}
    {#key interest.id}
      <CanvasView {screen} home={{ kind: 'interest', id: interest.id }} name={interest.name} />
    {/key}
  {:else}
  <div class="body" class:phone>
    {#if notes}
      <section class="notes" aria-label="Notes">
        <NoteList
          {screen}
          groups={screen.interestNotes.groups}
          done={screen.interestNotes.done}
          name={interest.name}
          onnew={newNote}
          {topicActions}
        />
      </section>
    {:else}
      <section class="tasks" aria-label="Tasks">
        {#if columns && groups.length}
          <ListColumns columns={shownColumns}>{@render taskGroups()}</ListColumns>
        {:else}
          {@render taskGroups()}
        {/if}
        {#if !groups.length}
          <EmptyState title="No open tasks" description={`Tasks under ${interest.name} or its topics show up here.`}>
            {#snippet action()}<Button variant="primary" shortcut={keyHint('C')} onclick={newTask}>New task</Button>{/snippet}
          </EmptyState>
        {/if}
        <div class="new-topic">
          <Button size="sm" onclick={() => (ui.ask = { kind: 'new-topic', area: interest.id })}>New topic here</Button>
        </div>
        <ClosedList {screen} title="Closed topics" topics={archived.projects} here={interest} />
        <ArchivedList {screen} tasks={archived.tasks} />
      </section>
    {/if}

    <section class="week" aria-label="This week">
      <InterestWeek value={f?.weekMs ?? 0} limit={budget} color={interestHue(interest)} />
      <!-- The weeks before this one, which only this page shows, captioned like the meter beside it. -->
      <figure class="history">
        <figcaption>Last 8 weeks</figcaption>
        {#if f?.weeks.some((ms) => ms > 0)}
          <Sparkbars
            values={f.weeks}
            limit={budget}
            label="Hours on {interest.name}, last 8 weeks"
            color={interestHue(interest)}
            format={hoursText}
            height={28}
            barWidth={10}
          />
        {:else}
          <span class="quiet">Nothing tracked yet</span>
        {/if}
      </figure>
    </section>
    <Description
      text={interest.notes}
      placeholder="What it is, in Markdown"
      onsave={(notes) => editInterest(screen.session.replica, interest, { notes })}
    />
  </div>
  {/if}
  {#snippet taskGroups()}
    {#each groups as g (g.project?.id ?? 'loose')}
      <ListGroup title={g.project?.name ?? 'No topic'} count={g.tasks.length} sticky collapsible={false}>
        {#snippet actions()}
          {#if g.project}{@render topicActions(g.project)}{/if}
        {/snippet}
        {#each g.tasks as task (task.id)}
          <TaskRow
            {task}
            key={screen.key(task)}
            child={false}
            selected={ui.selected === task.id}
            labels={screen.labelsOf(task)}
            home={undefined}
            progress={screen.progressOf(task)}
            checklist={screen.checklistProgressOf(task)}
            time={screen.timeOf(task)}
            running={screen.timerOn(task.id) !== null}
            ontimer={() => toggleTimer(screen.session.replica, task.id, screen.session.replica.clock.now())}
            showSpace={screen.space === 'all'}
            now={screen.now}
            onselect={() => (ui.selected = task.id)}
            onopen={() => ((ui.selected = task.id), (ui.open = task.id))}
            {columns}
            brief={phone}
          >
            {#snippet putAway()}<RowArchive {screen} {task} />{/snippet}
          </TaskRow>
        {/each}
        {#if g.project && !g.tasks.length}
          <p class="empty">
            No open tasks.
          </p>
        {/if}
      </ListGroup>
    {/each}
  {/snippet}
  {#if ui.editingInterest}<InterestDialog {screen} {interest} />{/if}
</main>

<style>
  .interest-page {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    position: relative;
    overflow: auto;
    padding-bottom: var(--page-end, 0);
  }

  /* What a row shows goes by the list's width. */
  .tasks {
    container: task-list / inline-size;
  }

  .week {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--mica-space-4) var(--mica-space-8);
  }

  .week :global(.interest-week) {
    flex: 1;
    min-width: 200px;
    max-width: 420px;
  }

  /* Each part keeps its own width: stretched to the caption, the chart's limit line would run past its last bar. */
  .history {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--mica-space-2);
    margin: 0;
  }

  .history figcaption {
    font: var(--mica-type-label-large);
    letter-spacing: var(--mica-tracking-label-large);
  }

  .history .quiet {
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }

  .empty {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
    margin: 0;
    padding: var(--mica-space-1) var(--mica-space-4);
    color: var(--mica-on-surface-variant);
  }

  .also {
    align-self: center;
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
  }

  .new-topic {
    padding: var(--mica-space-3) 0;
  }

  .habits {
    display: flex;
    flex-wrap: wrap;
    gap: var(--mica-space-1);
    margin-top: var(--mica-space-2);
  }

  .summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-2);
    margin: 0;
    color: var(--mica-on-surface-variant);
    font-size: var(--mica-font-size-sm);
  }

  .quiet {
    color: var(--mica-warn-text);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
    padding: var(--mica-space-3) var(--mica-space-4) var(--mica-space-6);
  }
</style>
