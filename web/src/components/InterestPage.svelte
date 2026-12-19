<script lang="ts">
  // One interest's own page: its name and why it matters at the top, with
  // Interests to go back to the list, then its state, this week's hours
  // against its budget and the last 8 weeks, then its description and its open
  // tasks grouped by project, loose ones last, in the task list's columns on
  // wide screens, or its notes behind the Tasks /
  // Notes switch. Its habits sit as one line under the header. Edit opens its
  // settings in a dialog.
  import { keyHint } from '../lib/keyboard.svelte';
  import { Badge, Button, CapacityMeter, EmptyState, IconChip, ListColumns, ListGroup, PageHeader, SegmentedControl, Sparkbars, iconPath, media, type Option } from 'mica';
  import { MediaQuery } from 'svelte/reactivity';
  import { habitHue, scheduleText } from '../lib/habits';
  import { STATE_NAMES, budgetIn, editInterest, hoursText, interestHue, taskGroups } from '../lib/interests';
  import { toggleTimer } from '../lib/time';
  import Description from './Description.svelte';
  import InterestDialog from './InterestDialog.svelte';
  import NoteList from './NoteList.svelte';
  import TaskRow, { rowColumns } from './TaskRow.svelte';
  import type { Screen } from '../lib/screen.svelte';
  import type { Interest } from '../lib/types';

  let { screen, interest, phone = false }: { screen: Screen; interest: Interest; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const f = $derived(screen.interestFacts.get(interest.id));
  const TABS: Option<'tasks' | 'notes'>[] = [
    { value: 'tasks', label: 'Tasks' },
    { value: 'notes', label: 'Notes' },
  ];
  const notes = $derived(ui.pageTab === 'notes');
  const groups = $derived(f ? taskGroups(f) : []);
  const budget = $derived(budgetIn(interest, screen.space ?? 'all'));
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

  const glyph = $derived(interest.icon && iconPath(interest.icon) ? interest.icon : undefined);
</script>

<main class="interest-page" data-interest={interest.id}>
  <PageHeader
    title={interest.name}
    description={interest.why || undefined}
    breadcrumb={[{ label: 'Interests', onclick: () => ui.showInterests() }]}
  >
    {#snippet icon()}
      <IconChip icon={glyph} color={interestHue(interest)} size="sm">
        {#if !glyph}{interest.name.trim().slice(0, 1).toUpperCase()}{/if}
      </IconChip>
    {/snippet}
    {#snippet actions()}
      <Button size="sm" variant="ghost" onclick={() => (ui.editingInterest = true)}>Edit</Button>
      <SegmentedControl label="Show" size="sm" options={TABS} value={ui.pageTab} onchange={(tab) => (ui.pageTab = tab)} />
      {#if !phone}
        {#if notes}
          <Button size="sm" shortcut={keyHint('C')} onclick={newNote}>New note</Button>
        {:else}
          <Button size="sm" shortcut={keyHint('C')} onclick={newTask}>New task</Button>
        {/if}
      {/if}
    {/snippet}
    {#snippet below()}
      <div class="week">
        <Badge variant="outline" size="sm" color={interest.state === 'active' ? 'green' : 'gray'}>{STATE_NAMES[interest.state]}</Badge>
        <CapacityMeter
          class="meter"
          label="This week"
          value={f?.weekMs ?? 0}
          limit={budget}
          color={interestHue(interest)}
          format={hoursText}
        />
        <Sparkbars
          values={f?.weeks ?? []}
          limit={budget}
          label="Hours on {interest.name}, last 8 weeks"
          color={interestHue(interest)}
          format={hoursText}
        />
      </div>
      {#if f?.quietDays}<p class="quiet">Nothing in {f.quietDays} days</p>{/if}
      {#if f?.habits.length}
        <div class="habits" aria-label="Habits">
          {#each f.habits as h (h.id)}
            {@const hIcon = h.icon && iconPath(h.icon) ? h.icon : undefined}
            <Button variant="ghost" size="sm" title={scheduleText(h)} onclick={() => (ui.showHabits(), (ui.habit = h.id))}>
              {#snippet icon()}
                <IconChip icon={hIcon} color={habitHue(h)} size="sm">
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
  <div class="body" class:phone>
    <Description
      text={interest.notes}
      placeholder="What it is, in Markdown"
      onsave={(notes) => editInterest(screen.session.replica, interest, { notes })}
    />

    {#if notes}
      <section class="notes" aria-label="Notes">
        <NoteList {screen} notes={screen.interestNotes} name={interest.name} onnew={newNote} />
      </section>
    {:else}
      <section class="tasks" aria-label="Tasks">
        {#if columns && groups.length}
          <ListColumns columns={shownColumns}>{@render taskGroups()}</ListColumns>
        {:else}
          {@render taskGroups()}
        {/if}
        {#if !groups.length}
          <EmptyState title="No open tasks" description={`Tasks under ${interest.name} or its projects show up here.`}>
            {#snippet action()}<Button variant="primary" shortcut={keyHint('C')} onclick={newTask}>New task</Button>{/snippet}
          </EmptyState>
        {/if}
      </section>
    {/if}
  </div>
  {#snippet taskGroups()}
    {#each groups as g (g.project?.id ?? 'loose')}
      <ListGroup title={g.project?.name ?? 'No project'} count={g.tasks.length} sticky collapsible={false}>
        {#each g.tasks as task (task.id)}
          <TaskRow
            {task}
            key={screen.key(task)}
            child={false}
            selected={ui.selected === task.id}
            labels={screen.labelsOf(task)}
            project={undefined}
            progress={screen.progressOf(task)}
            checklist={screen.checklistProgressOf(task)}
            time={screen.timeOf(task)}
            running={screen.timerOn(task.id) !== null}
            ontimer={() => toggleTimer(screen.session.replica, task.id, Date.now())}
            mark={screen.markOf(task)}
            showSpace={screen.space === 'all'}
            now={screen.now}
            onselect={() => (ui.selected = task.id)}
            onopen={() => ((ui.selected = task.id), (ui.open = task.id))}
            {columns}
          />
        {/each}
        {#if g.project && !g.tasks.length}
          <Button variant="ghost" size="sm" onclick={() => ui.showProject(g.project!.id)}>Nothing open. Open {g.project.name}</Button>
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
    overflow: auto;
  }

  .week {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--mica-space-4);
  }

  .week :global(.meter) {
    flex: 1;
    min-width: 200px;
    max-width: 360px;
  }

  .habits {
    display: flex;
    flex-wrap: wrap;
    gap: var(--mica-space-1);
    margin-top: var(--mica-space-2);
  }

  .quiet {
    margin: var(--mica-space-1) 0 0;
    color: var(--mica-warn-text);
    font-size: var(--mica-font-size-sm);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
    padding: var(--mica-space-3) var(--mica-space-4) var(--mica-space-6);
  }
</style>
