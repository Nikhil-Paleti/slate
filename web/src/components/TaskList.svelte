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
  import { editTopic, setStatus } from '../lib/actions';
  import { changeStatus, dropCard } from '../lib/planning.svelte';
  import { topicSpaces } from '../lib/space-items';
  import { canvasId, ensureCanvas, moveToFrame } from '../lib/canvas';
  import { isTyping, plain } from '../lib/keys';
  import type { Screen } from '../lib/screen.svelte';
  import { topicMenu } from '../lib/topic-menus';
  import type { View } from '../lib/ui.svelte';
  import type { GroupBy } from '../lib/view';
  import About from './About.svelte';
  import AboutArrow from './AboutArrow.svelte';
  import Board from './Board.svelte';
  import ArchivedList from './ArchivedList.svelte';
  import PlanTip from './PlanTip.svelte';
  import TaskGroups from './TaskGroups.svelte';
  import TopicSpaces from './TopicSpaces.svelte';
  import CanvasView from './CanvasView.svelte';
  import GroupMenu, { type Grouping } from './GroupMenu.svelte';
  import ViewBar from './ViewBar.svelte';
  import { filtering } from '../lib/filters';
  import { isNote } from '../lib/types';
  import { quoted } from '../lib/names';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  /** A topic's page has a canvas too; the phone has no room for a board or a canvas. */
  const VIEWS: Option<View>[] = $derived([
    { value: 'list', label: 'List', hint: phone ? undefined : keyHint('L') },
    ...(phone ? [] : [{ value: 'board' as const, label: 'Board', hint: keyHint('B') }]),
    ...(screen.topic && !phone ? [{ value: 'canvas' as const, label: 'Canvas', hint: keyHint('V') }] : []),
  ]);
  const ui = $derived(screen.ui);
  /** What the bar's switch is on. A phone always shows the list. */
  const view = $derived<View>(phone ? 'list' : ui.view);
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

  /** In the Inbox, with nothing narrowing it: how many tasks still need a plan. */
  const unplanned = $derived(screen.topic || filtering(screen.filters) ? 0 : screen.unplanned.length);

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
      const { frame, name } = group;
      const canvas = ensureCanvas(r, { kind: 'topic', id: screen.topic.id });
      const was = task.status;
      // A note keeps no status, as on the canvas.
      const status = (!isNote(task) && frame && r.frames.get(frame)?.lane) || was;
      changeStatus(screen, task, status, () => {
        const back = moveToFrame(r, canvas, id, frame);
        setStatus(r, r.tasks.get(id)!, status);
        ui.say(`${quoted(task)} moved to ${name}`, () => {
          setStatus(r, r.tasks.get(id)!, was);
          back();
        });
      });
      return;
    }
    const others = group.rows.filter((row) => !row.copy).map((row) => row.task).filter((t) => t.id !== id);
    dropCard(screen, { ...group, tasks: others }, task, index ?? others.length);
  }

  /** ? shows or hides the keyboard hints. */
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== '?' || phone || e.defaultPrevented || !plain(e) || isTyping(e)) return;
    if (ui.open || ui.palette || ui.settings) return;
    ui.keyHints = !ui.keyHints;
    e.preventDefault();
  }

  /** A new card, in the topic being looked at, like a board column's +. */
  function newTask() {
    ui.addTo = null;
    ui.adding = '';
  }
</script>

<svelte:window {onkeydown} />

{#snippet grouping()}
  <GroupMenu {screen} {groupings} value={screen.groupBy} onchange={(by) => screen.group(by as GroupBy)} />
{/snippet}

{#snippet end()}
  {#if canvas}
    <Button size="sm" variant="ghost" onclick={tidy}>Arrange</Button>
  {:else}
    {@render grouping()}
  {/if}
{/snippet}

<main class="list" class:whole={screen.topic && view === 'list'}>
  <PageHeader title={screen.title} {breadcrumb}>
    {#snippet actions()}
      <!-- A phone's Inbox has one view, so its grouping sits by the title instead of on a row alone. -->
      {#if phone && !screen.topic}{@render grouping()}{/if}
      {#if !phone}
        <Button size="sm" shortcut={keyHint('C')} onclick={newTask}>New card</Button>
      {/if}
      {#if screen.topic}
        <AboutArrow {ui} id={screen.topic.id} />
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
      {#if screen.topic}
        {@const topic = screen.topic}
        {#if !ui.hiddenAbouts.includes(topic.id)}
          {#key topic.id}
            <About
              of={topic.id}
              text={topic.description}
              name={topic.name}
              fixed={view !== 'list'}
              onsave={(description, id) => {
                const it = screen.session.replica.topics.get(id);
                if (it) editTopic(screen.session.replica, it, it.name, description);
              }}
            />
          {/key}
        {/if}
        <TopicSpaces {screen} {topic} />
      {/if}
      <ViewBar {screen} {phone} views={VIEWS} {view} onview={(next) => ui.showAs(next)} end={phone && !screen.topic ? undefined : end} />
    {/snippet}
  </PageHeader>

  {#if canvas && screen.topic}
    {#key screen.topic.id}
      <CanvasView {screen} home={{ kind: 'topic', id: screen.topic.id }} name={screen.topic.name} />
    {/key}
  {:else if view === 'board'}
    <Board {screen} />
  {:else}
    <div class="rows">
      {#if unplanned}
        <PlanTip
          text="{unplanned} {unplanned === 1 ? 'task has' : 'tasks have'} no estimate or day yet."
          onshow={() => screen.filter({ day: ['unplanned'] })}
        />
      {/if}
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
          <SkeletonRows count={8} leading="icon" label="Loading your cards" />
        {:else if screen.empty === 'filtered'}
          <EmptyState title="No cards match" description="The filters that are on hide every card here.">
            {#snippet action()}<Button onclick={() => screen.filter({})}>Clear filters</Button>{/snippet}
          </EmptyState>
        {:else if screen.empty === 'done'}
          <EmptyState title="Nothing left to do" description="Every task here is done. Nice work." />
        {:else}
          <EmptyState
            title="No cards yet"
            description={screen.topic
              ? `Cards you add to ${screen.topic.name} show up here.`
              : 'Cards you add show up here.'}
          >
            {#snippet action()}<Button variant="primary" shortcut={keyHint('C')} onclick={newTask}>New card</Button>{/snippet}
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

  /* A topic's list scrolls with its header, as a space's does, so a long
     description never takes the list's room. */
  .whole {
    position: relative;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .whole > :global(:not(.rows)) {
    flex: none;
  }

  .whole .rows {
    flex: 1 0 auto;
    overflow: visible;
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
