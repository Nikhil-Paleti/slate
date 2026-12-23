<script lang="ts">
  import { keyHint } from '../lib/keyboard.svelte';
  import {
    Button,
    EmptyState,
    Icon,
    Kbd,
    ListDrag,
    Menu,
    PageHeader,
    SkeletonRows,
    type ListMove,
    type Option,
  } from 'mica';
  import { moveCard, setStatus } from '../lib/actions';
  import { topicSpaces } from '../lib/space-items';
  import { canvasId, ensureCanvas, moveToFrame } from '../lib/canvas';
  import { isTyping, plain } from '../lib/keys';
  import type { Screen } from '../lib/screen.svelte';
  import { topicMenu } from '../lib/topic-menus';
  import type { View } from '../lib/ui.svelte';
  import type { GroupBy } from '../lib/view';
  import Board from './Board.svelte';
  import ArchivedList from './ArchivedList.svelte';
  import NoteList from './NoteList.svelte';
  import TopicHeader from './TopicHeader.svelte';
  import TaskGroups from './TaskGroups.svelte';
  import TopicSpaces from './TopicSpaces.svelte';
  import CanvasView from './CanvasView.svelte';
  import GroupMenu, { type Grouping } from './GroupMenu.svelte';
  import ViewBar from './ViewBar.svelte';
  import { quoted } from '../lib/names';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  /** A topic's page has a canvas and notes too; the phone has no room for a board or a canvas. */
  const VIEWS: Option<View>[] = $derived([
    { value: 'list', label: 'List', hint: phone ? undefined : keyHint('L') },
    ...(phone ? [] : [{ value: 'board' as const, label: 'Board', hint: keyHint('B') }]),
    ...(screen.topic && !phone ? [{ value: 'canvas' as const, label: 'Canvas', hint: keyHint('V') }] : []),
    ...(screen.topic ? [{ value: 'notes' as const, label: 'Notes' }] : []),
  ]);
  const ui = $derived(screen.ui);
  /** What the bar's switch is on. A phone's tasks are always the list. */
  const view = $derived<View>(phone && ui.view !== 'notes' ? 'list' : ui.view);
  const notes = $derived(view === 'notes');
  /** A topic's canvas: tasks and notes together. */
  const canvas = $derived(view === 'canvas');

  /** A topic's main space, or the page that sorts it while it has none. */
  const mainSpace = $derived(
    screen.topic
      ? topicSpaces(screen.topic, screen.session.replica).find((a) => a.state !== 'archived')
      : undefined,
  );
  /** A topic sits under its main space; a view stands on its own. */
  const breadcrumb = $derived(
    screen.topic
      ? [
          { label: 'Spaces', onclick: () => ui.showSpaces() },
          mainSpace
            ? { label: mainSpace.name, onclick: () => ui.showSpace(mainSpace.id) }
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
    ...(screen.topic && view !== 'board' ? [{ value: 'frame', label: 'Frame' }] : []),
  ]);

  /** Tidies the topic's canvas into rows, frame by frame, with Undo. */
  function tidy() {
    if (!screen.topic) return;
    ui.arrangeAsk = canvasId(screen.topic.id);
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
      if (!screen.topic) return;
      const canvas = ensureCanvas(r, { kind: 'topic', id: screen.topic.id });
      const back = moveToFrame(r, canvas, id, group.frame);
      const lane = group.frame ? r.frames.get(group.frame)?.lane : null;
      const was = task.status;
      if (lane && was !== lane) setStatus(r, task, lane);
      ui.say(`${quoted(task)} moved to ${group.name}`, () => {
        if (lane && was !== lane) setStatus(r, r.tasks.get(id)!, was);
        back();
      });
      return;
    }
    const others = group.rows.filter((row) => !row.copy).map((row) => row.task).filter((t) => t.id !== id);
    moveCard(r, { key: group.key, name: group.name, status: group.status, priority: group.priority, tasks: others }, task, index ?? others.length);
  }

  /** ? shows or hides the keyboard hints. */
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== '?' || phone || e.defaultPrevented || !plain(e) || isTyping(e)) return;
    if (ui.open || ui.palette || ui.adding !== null || ui.settings) return;
    ui.keyHints = !ui.keyHints;
    e.preventDefault();
  }

  /** Quick-add, in the topic being looked at, like a board column's +. */
  function newTask() {
    ui.addTo = null;
    ui.adding = '';
  }

  /** Quick-add as a note, in the topic being looked at. */
  function newNote() {
    ui.addTo = null;
    ui.newNote();
  }
</script>

<svelte:window {onkeydown} />

{#snippet grouping()}
  <GroupMenu {screen} {groupings} value={screen.groupBy} onchange={(by) => screen.group(by as GroupBy)} />
{/snippet}

{#snippet end()}
  {#if canvas}
    <Button size="sm" variant="ghost" onclick={tidy}>Arrange</Button>
  {:else if !notes}
    {@render grouping()}
  {/if}
{/snippet}

<main class="list">
  <PageHeader title={screen.title} {breadcrumb}>
    {#snippet actions()}
      <!-- A phone's Inbox has one view, so its grouping sits by the title instead of on a row alone. -->
      {#if phone && !screen.topic}{@render grouping()}{/if}
      {#if !phone}
        {#if notes}
          <Button size="sm" shortcut={keyHint('C')} onclick={newNote}>New note</Button>
        {:else}
          <Button size="sm" shortcut={keyHint('C')} onclick={newTask}>New task</Button>
        {/if}
      {/if}
      {#if screen.topic}
        <Menu label="Actions for {screen.topic.name}" items={topicMenu(screen, screen.topic, true)} align="end">
          {#snippet trigger(props)}
            <Button {...props as object} variant="ghost" size="sm" label="More for {screen.topic?.name}">
              {#snippet icon()}<Icon name="more" />{/snippet}
            </Button>
          {/snippet}
        </Menu>
      {/if}
    {/snippet}
    {#snippet below()}
      {#if screen.topic}<TopicSpaces {screen} topic={screen.topic} />{/if}
      <ViewBar {screen} {phone} views={VIEWS} {view} onview={show} end={phone && !screen.topic ? undefined : end} />
    {/snippet}
  </PageHeader>

  {#if canvas && screen.topic}
    {#key screen.topic.id}
      <CanvasView {screen} home={{ kind: 'topic', id: screen.topic.id }} name={screen.topic.name} />
    {/key}
  {:else if notes && screen.topic}
    <div class="rows">
      {#key screen.topic.id}<TopicHeader {screen} topic={screen.topic} />{/key}
      <NoteList
        {screen}
        groups={[{ topic: null, notes: screen.topicNotes.open }]}
        done={screen.topicNotes.done}
        name={screen.topic.name}
        onnew={newNote}
      />
    </div>
  {:else if view === 'board'}
    {#if screen.topic}<div class="about">{#key screen.topic.id}<TopicHeader {screen} topic={screen.topic} />{/key}</div>{/if}
    <Board {screen} />
  {:else}
    <div class="rows">
      {#if screen.topic}{#key screen.topic.id}<TopicHeader {screen} topic={screen.topic} />{/key}{/if}
      <ListDrag onmove={moved}>
        <TaskGroups {screen} {phone} home={!screen.topic} />
      </ListDrag>
      {#if screen.topic}<ArchivedList {screen} tasks={screen.topicArchived} />{/if}
      {#if !screen.groups.length}
        {#if screen.empty === 'reload'}
          <EmptyState title="Reload to open slate" description={screen.session.reload ?? undefined}>
            {#snippet action()}<Button variant="primary" onclick={() => location.reload()}>Reload</Button>{/snippet}
          </EmptyState>
        {:else if screen.empty === 'loading'}
          <SkeletonRows count={8} leading="icon" label="Loading your tasks" />
        {:else if screen.empty === 'filtered'}
          <EmptyState title="No tasks match" description="The filters that are on hide every task here.">
            {#snippet action()}<Button onclick={() => screen.filter({})}>Clear filters</Button>{/snippet}
          </EmptyState>
        {:else if screen.empty === 'done'}
          <EmptyState title="Nothing left to do" description="Every task here is done. Nice work." />
        {:else}
          <EmptyState
            title="No tasks yet"
            description={screen.topic
              ? `Tasks you add to ${screen.topic.name} show up here.`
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
