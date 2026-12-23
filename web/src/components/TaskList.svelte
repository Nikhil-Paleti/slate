<script lang="ts">
  import { keyHint } from '../lib/keyboard.svelte';
  import {
    Badge,
    Button,
    EmptyState,
    Kbd,
    ListDrag,
    Menu,
    PageHeader,
    SkeletonRows,
    type ListMove,
    type Option,
  } from 'mica';
  import { moveCard, setStatus } from '../lib/actions';
  import { topicAreas } from '../lib/areas';
  import { topicClosed } from '../lib/closing';
  import { canvasId, ensureCanvas, moveToFrame } from '../lib/canvas';
  import { isTyping, plain } from '../lib/keys';
  import type { Screen } from '../lib/screen.svelte';
  import { bringTopicBack, topicMenu } from '../lib/topic-menus';
  import type { View } from '../lib/ui.svelte';
  import type { GroupBy } from '../lib/view';
  import Board from './Board.svelte';
  import ArchivedList from './ArchivedList.svelte';
  import NoteList from './NoteList.svelte';
  import ProjectHeader from './ProjectHeader.svelte';
  import TaskGroups from './TaskGroups.svelte';
  import TopicAreas from './TopicAreas.svelte';
  import CanvasView from './CanvasView.svelte';
  import GroupMenu, { type Grouping } from './GroupMenu.svelte';
  import ViewBar from './ViewBar.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  /** A topic's page has a canvas and notes too; the phone has no room for a board or a canvas. */
  const VIEWS: Option<View>[] = $derived([
    { value: 'list', label: 'List', hint: phone ? undefined : keyHint('L') },
    ...(phone ? [] : [{ value: 'board' as const, label: 'Board', hint: keyHint('B') }]),
    ...(screen.project && !phone ? [{ value: 'canvas' as const, label: 'Canvas', hint: keyHint('V') }] : []),
    ...(screen.project ? [{ value: 'notes' as const, label: 'Notes' }] : []),
  ]);
  const ui = $derived(screen.ui);
  /** What the bar's switch is on. A phone's tasks are always the list. */
  const view = $derived<View>(phone && ui.view !== 'notes' ? 'list' : ui.view);
  const notes = $derived(view === 'notes');
  /** A topic's canvas: tasks and notes together. */
  const canvas = $derived(view === 'canvas');

  /** A topic's main area, or the page that sorts it while it has none. */
  const mainArea = $derived(
    screen.project
      ? topicAreas(screen.project, screen.session.replica).find((a) => a.state !== 'archived')
      : undefined,
  );
  /** A topic sits under its main area; a view stands on its own. */
  const breadcrumb = $derived(
    screen.project
      ? [
          { label: 'Areas', onclick: () => ui.showInterests() },
          mainArea
            ? { label: mainArea.name, onclick: () => ui.showInterest(mainArea.id) }
            : { label: 'To sort', onclick: () => ui.showSort() },
        ]
      : [],
  );

  /** The phone's list leaves the view the topic has on a wide screen alone. */
  function show(next: View) {
    if (phone) ui.showNotes(next === 'notes');
    else ui.showAs(next);
  }

  /** What this page's rows can group by: a topic's list can follow the frames on its canvas. */
  const groupings = $derived<Grouping[]>([
    { value: 'status', label: 'Status' },
    { value: 'priority', label: 'Priority' },
    ...(screen.project && view !== 'board' ? [{ value: 'frame', label: 'Frame' }] : []),
  ]);

  /** Tidies the project's canvas into rows, frame by frame, with Undo. */
  function tidy() {
    if (!screen.project) return;
    ui.arrangeAsk = canvasId(screen.project.id);
  }

  /**
   * A row dragged into another group: by frame, its card moves into that
   * frame on the canvas (a lane sets its status too), with Undo; by status or
   * priority, it takes the group's, at the place it was dropped.
   */
  function moved({ id, to, index }: ListMove) {
    const r = screen.session.replica;
    const task = r.tasks.get(id);
    const group = screen.groups.find((g) => g.key === to);
    if (!task || !group) return;
    ui.selected = id;
    if (group.frame !== undefined) {
      if (!screen.project) return;
      const canvas = ensureCanvas(r, { kind: 'project', id: screen.project.id });
      const back = moveToFrame(r, canvas, id, group.frame);
      const lane = group.frame ? r.frames.get(group.frame)?.lane : null;
      const was = task.status;
      if (lane && was !== lane) setStatus(r, task, lane);
      ui.say(`${screen.key(task)} moved to ${group.name}`, () => {
        if (lane && was !== lane) setStatus(r, r.tasks.get(id)!, was);
        back();
      });
      return;
    }
    const others = group.rows.map((row) => row.task).filter((t) => t.id !== id);
    moveCard(r, { key: group.key, name: group.name, status: group.status, priority: group.priority, tasks: others }, task, index ?? others.length);
  }

  /** ? shows or hides the keyboard hints. */
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== '?' || phone || e.defaultPrevented || !plain(e) || isTyping(e)) return;
    if (ui.open || ui.palette || ui.adding !== null || ui.settings) return;
    ui.keyHints = !ui.keyHints;
    e.preventDefault();
  }

  /** Quick-add, in the project being looked at, like a board column's +. */
  function newTask() {
    ui.addTo = null;
    ui.adding = '';
  }

  /** Quick-add as a note, in the project being looked at. */
  function newNote() {
    ui.addTo = null;
    ui.newNote();
  }
</script>

<svelte:window {onkeydown} />

{#snippet grouping()}
  <GroupMenu {screen} {groupings} value={screen.groupBy} onchange={(by) => screen.group(by as GroupBy)} />
{/snippet}

<main class="list">
  <PageHeader title={screen.title} {breadcrumb}>
    {#snippet actions()}
      {#if screen.project && topicClosed(screen.project, screen.session.replica)}
        {@const topic = screen.project}
        <Badge color="gray" variant="soft">Closed</Badge>
        <Button size="sm" variant="ghost" onclick={() => bringTopicBack(screen, topic)}>Reopen</Button>
      {/if}
      <!-- A phone's Inbox has one view, so its grouping sits by the title instead of on a row alone. -->
      {#if phone && !screen.project}{@render grouping()}{/if}
      {#if !phone}
        {#if notes}
          <Button size="sm" shortcut={keyHint('C')} onclick={newNote}>New note</Button>
        {:else}
          <Button size="sm" shortcut={keyHint('C')} onclick={newTask}>New task</Button>
        {/if}
      {/if}
      {#if screen.project}
        <Menu label="Actions for {screen.project.name}" items={topicMenu(screen, screen.project)} align="end">
          {#snippet trigger(props)}
            <Button {...props as object} variant="ghost" size="sm">More</Button>
          {/snippet}
        </Menu>
      {/if}
    {/snippet}
    {#snippet below()}
      {#if screen.project}<TopicAreas {screen} topic={screen.project} />{/if}
      <!-- The canvas and the notes take no filters yet. -->
      <ViewBar {screen} {phone} views={VIEWS} {view} onview={show} filters={canvas || notes ? [] : screen.filterKinds}>
        {#snippet end()}
          {#if canvas}
            <Button size="sm" variant="ghost" onclick={tidy}>Arrange</Button>
          {:else if !notes && !(phone && !screen.project)}
            {@render grouping()}
          {/if}
        {/snippet}
      </ViewBar>
    {/snippet}
  </PageHeader>

  {#if canvas && screen.project}
    {#key screen.project.id}
      <CanvasView {screen} home={{ kind: 'project', id: screen.project.id }} name={screen.project.name} />
    {/key}
  {:else if notes && screen.project}
    <div class="rows">
      {#key screen.project.id}<ProjectHeader {screen} project={screen.project} />{/key}
      <NoteList
        {screen}
        groups={[{ project: null, notes: screen.projectNotes.open }]}
        done={screen.projectNotes.done}
        name={screen.project.name}
        onnew={newNote}
      />
    </div>
  {:else if view === 'board'}
    {#if screen.project}<div class="about">{#key screen.project.id}<ProjectHeader {screen} project={screen.project} />{/key}</div>{/if}
    <Board {screen} />
  {:else}
    <div class="rows">
      {#if screen.project}{#key screen.project.id}<ProjectHeader {screen} project={screen.project} />{/key}{/if}
      <ListDrag onmove={moved}>
        <TaskGroups {screen} {phone} home={!screen.project} />
      </ListDrag>
      {#if screen.project}<ArchivedList {screen} tasks={screen.projectArchived} />{/if}
      {#if !screen.groups.length}
        {#if screen.empty === 'reload'}
          <EmptyState title="Reload to open slate" description={screen.session.reload ?? undefined}>
            {#snippet action()}<Button variant="primary" onclick={() => location.reload()}>Reload</Button>{/snippet}
          </EmptyState>
        {:else if screen.empty === 'loading'}
          <SkeletonRows count={8} leading="icon" label="Loading your tasks" />
        {:else if screen.empty === 'no-spaces'}
          <EmptyState title="No spaces yet" description="A space keeps one part of your life's tasks together, like Garden or Side projects. Make one to start adding tasks.">
            {#snippet action()}<Button variant="primary" onclick={() => (ui.newSpace = true)}>New space</Button>{/snippet}
          </EmptyState>
        {:else if screen.empty === 'filtered'}
          <EmptyState title="No tasks match" description="The filters that are on hide every task here.">
            {#snippet action()}<Button onclick={() => screen.filter({})}>Clear filters</Button>{/snippet}
          </EmptyState>
        {:else if screen.empty === 'done'}
          <EmptyState title="Nothing left to do" description="Every task here is done. Nice work." />
        {:else}
          <EmptyState
            title="No tasks yet"
            description={screen.project
              ? `Tasks you add to ${screen.project.name} show up here.`
              : 'Tasks you add show up here.'}
          >
            {#snippet action()}<Button variant="primary" shortcut={keyHint('C')} onclick={newTask}>New task</Button>{/snippet}
          </EmptyState>
        {/if}
      {/if}
    </div>
  {/if}

  <!-- Shown on ?, so they don't sit under every list. -->
  {#if !phone && ui.keyHints}
    <footer aria-hidden="true">
      {#if canvas}
        <span>Drag a card to move it, or one from the side to place it. Double-click opens it.</span>
        <span class="right"><Kbd keys="⌫" variant="outline" /> removes the selected links</span>
      {:else if view === 'board'}
        <span>Drag a card to change its {screen.groupBy === 'priority' ? 'priority' : 'status'}. Done tasks stay on the list.</span>
        <span class="right"><Kbd keys="⇧" variant="outline" /> + arrows move a card without the mouse</span>
      {:else}
        <span><Kbd keys="J" variant="outline" /> <Kbd keys="K" variant="outline" /> move</span>
        <span><Kbd keys="↵" variant="outline" /> open</span>
        <span><Kbd keys="S" variant="outline" /> status</span>
        <span><Kbd keys="P" variant="outline" /> priority</span>
        <span><Kbd keys="E" variant="outline" /> archive</span>
        <span>
          {#each screen.spaces as _, n (n)}<Kbd keys={String(n + 1)} variant="outline" />{' '}{/each}<Kbd
            keys={String(screen.spaces.length + 1)}
            variant="outline"
          />
          space
        </span>
      {/if}
    </footer>
  {/if}
</main>

<style>
  .list {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .about {
    max-height: 40%;
    position: relative;
    overflow-y: auto;
    padding-inline: var(--mica-space-4);
  }

  .rows {
    /* What a row shows goes by the list's width. */
    container: task-list / inline-size;
    flex: 1;
    position: relative;
    overflow-y: auto;
    overscroll-behavior: contain;
    /* The lists' edges line up with the page's title. */
    padding: 0 var(--mica-space-4) var(--page-end, 0);
  }

  .right {
    margin-left: auto;
  }

  footer {
    display: flex;
    gap: 16px;
    padding: 8px 16px;
    border-top: 1px solid var(--mica-outline-variant);
    font-size: 12px;
    color: var(--mica-on-surface-variant);
  }
</style>
