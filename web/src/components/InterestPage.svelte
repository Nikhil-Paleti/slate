<script lang="ts">
  // One interest's own page: its name and why it matters at the top, with
  // Interests to go back to the list, then one line with its state and this
  // week's hours against its budget, its habits, and the bar with its views,
  // filters and grouping. Its open tasks come next, grouped by project with
  // the loose ones last (or its notes, grouped the same), so they fill the
  // first screen. The week's meter, the last 8 weeks and its description sit
  // below them. Its menu edits, closes and deletes it.
  import { canvasId } from '../lib/canvas';
  import { keyHint } from '../lib/keyboard.svelte';
  import { Button, EmptyState, Icon, IconChip, Menu, PageHeader, Sparkbars, iconPath, type MenuItem, type Option } from 'mica';
  import { habitHue, scheduleText } from '../lib/habits';
  import { STATE_NAMES, budgetIn, editInterest, hoursText, interestHue } from '../lib/interests';
  import Board from './Board.svelte';
  import CanvasView from './CanvasView.svelte';
  import Description from './Description.svelte';
  import InterestDialog from './InterestDialog.svelte';
  import InterestWeek from './InterestWeek.svelte';
  import ArchivedList from './ArchivedList.svelte';
  import ClosedList from './ClosedList.svelte';
  import NoteList from './NoteList.svelte';
  import GroupMenu from './GroupMenu.svelte';
  import StateMenu from './StateMenu.svelte';
  import TaskGroups from './TaskGroups.svelte';
  import ViewBar from './ViewBar.svelte';
  import type { Screen } from '../lib/screen.svelte';
  import { topicAreas } from '../lib/areas';
  import { areaMenu, areaStates, bringAreaBack, topicMenu } from '../lib/topic-menus';
  import { filtering } from '../lib/filters';
  import type { Interest, Project } from '../lib/types';
  import type { View } from '../lib/ui.svelte';
  import type { GroupBy } from '../lib/view';
  import AreaIcon from './AreaIcon.svelte';

  let { screen, interest, phone = false }: { screen: Screen; interest: Interest; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const f = $derived(screen.interestFacts.get(interest.id));
  // A board and a canvas need room to drag cards about, so the phone keeps to the lists.
  const VIEWS = $derived<Option<View>[]>([
    { value: 'list', label: 'List', hint: phone ? undefined : keyHint('L') },
    ...(phone
      ? []
      : [
          { value: 'board' as const, label: 'Board', hint: keyHint('B') },
          { value: 'canvas' as const, label: 'Canvas', hint: keyHint('V') },
        ]),
    { value: 'notes', label: 'Notes' },
  ]);
  /** What the bar's switch is on. A phone's tasks are always the list. */
  const view = $derived<View>(phone && ui.view !== 'notes' ? 'list' : ui.view);
  const notes = $derived(view === 'notes');
  /** The interest's canvas: its own tasks and notes as cards, in place of the lists and the week. */
  const canvas = $derived(view === 'canvas');

  /** The phone's list leaves the view the area has on a wide screen alone. */
  function show(next: View) {
    if (phone) ui.showNotes(next === 'notes');
    else ui.showAs(next);
  }

  /** Its closed projects and archived work, folded at the foot of the page. */
  const archived = $derived(screen.archivedOfInterest(interest.id));
  const budget = $derived(budgetIn(interest, screen.space ?? 'all'));
  /** The week in one line: "2h of 4h this week", or "2h this week" with no budget. */
  const weekLine = $derived(
    budget ? `${hoursText(f?.weekMs ?? 0)} of ${hoursText(budget)} this week` : `${hoursText(f?.weekMs ?? 0)} this week`,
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
      {#if !phone}
        {#if notes}
          <Button size="sm" shortcut={keyHint('C')} onclick={newNote}>New note</Button>
        {:else}
          <Button size="sm" shortcut={keyHint('C')} onclick={newTask}>New task</Button>
        {/if}
      {/if}
      {@render more(interest.name, areaMenu(screen, interest, true))}
    {/snippet}
    {#snippet below()}
      <div class="summary">
        <StateMenu
          state={STATE_NAMES[interest.state]}
          items={areaStates(screen, interest)}
          onreopen={interest.state === 'archived' ? () => bringAreaBack(screen, interest) : undefined}
        />
        <span>{weekLine}</span>
        {#if f?.quietDays}<span class="quiet">Nothing in {f.quietDays} days</span>{/if}
      </div>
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
      <ViewBar {screen} {phone} views={VIEWS} {view} onview={show}>
        {#snippet end()}
          {#if canvas}
            <Button size="sm" variant="ghost" onclick={tidy}>Arrange</Button>
          {:else if !notes}
            <GroupMenu
              {screen}
              groupings={[
                ...(view === 'board' ? [] : [{ value: 'topic', label: 'Topic' }]),
                { value: 'status', label: 'Status' },
                { value: 'priority', label: 'Priority' },
              ]}
              value={screen.groupBy}
              onchange={(by) => screen.group(by as GroupBy)}
            />
          {/if}
        {/snippet}
      </ViewBar>
    {/snippet}
  </PageHeader>
  {#if canvas}
    {#key interest.id}
      <CanvasView {screen} home={{ kind: 'interest', id: interest.id }} name={interest.name} />
    {/key}
  {:else if view === 'board'}
    <Board {screen} />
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
        <TaskGroups {screen} {phone} home={screen.groupBy !== 'topic'} {topicActions} />
        {#if screen.empty === 'filtered' || (screen.empty === 'done' && filtering(screen.filters))}
          <EmptyState title="No tasks match" description="The filters that are on hide every task here.">
            {#snippet action()}<Button onclick={() => screen.filter({})}>Clear filters</Button>{/snippet}
          </EmptyState>
        {:else if !screen.groups.length}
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
    /* The state's words sit in from its button's edge: this lines them up with the title. */
    margin-left: calc(-1 * var(--mica-space-3));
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
