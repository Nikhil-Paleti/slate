<script lang="ts">
  import { keyHint } from '../lib/keyboard.svelte';
  import {
    Badge,
    Button,
    EmptyState,
    Kbd,
    ListColumns,
    ListDrag,
    ListGroup,
    Menu,
    PageHeader,
    PriorityIcon,
    SegmentedControl,
    SkeletonRows,
    StatusIcon,
    type ListMove,
    type MenuItem,
    type Option,
    media,
  } from 'mica';
  import { MediaQuery } from 'svelte/reactivity';
  import { moveCard, setStatus, unarchiveProject } from '../lib/actions';
  import { projectArchived } from '../lib/archive';
  import { topicAreas } from '../lib/areas';
  import { canvasId, ensureCanvas, moveToFrame } from '../lib/canvas';
  import { isTyping, plain } from '../lib/keys';
  import { openInOf } from '../lib/settings';
  import { toggleTimer } from '../lib/time';
  import type { Screen } from '../lib/screen.svelte';
  import { topicMenu } from '../lib/topic-menus';
  import type { Task } from '../lib/types';
  import type { Layout } from '../lib/ui.svelte';
  import { VIEW_NAMES, type ViewName } from '../lib/view';
  import Board from './Board.svelte';
  import ArchivedList from './ArchivedList.svelte';
  import NoteList from './NoteList.svelte';
  import ProjectHeader from './ProjectHeader.svelte';
  import RowArchive from './RowArchive.svelte';
  import TaskRow, { rowColumns } from './TaskRow.svelte';
  import TopicAreas from './TopicAreas.svelte';
  import CanvasView from './CanvasView.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const FILTERS: Option<ViewName>[] = (['inbox', 'no_area', 'in_progress', 'due_soon'] as const).map((v) => ({
    value: v,
    label: VIEW_NAMES[v],
  }));
  const TABS: Option<'tasks' | 'notes'>[] = [
    { value: 'tasks', label: 'Tasks' },
    { value: 'notes', label: 'Notes' },
  ];
  /** A task open in the side bar takes width from the header, so its buttons go without their key hints and stay on one line. */
  const beside = $derived(screen.ui.open !== null && openInOf(screen.session.replica) === 'side');
  const hint = (key: string) => (beside ? undefined : keyHint(key));
  const LAYOUTS: Option<Layout>[] = $derived([
    { value: 'list', label: 'List', hint: hint('L') },
    { value: 'board', label: 'Board', hint: hint('B') },
    // A canvas is a project's own, so only its page offers one.
    ...(screen.project ? [{ value: 'canvas' as const, label: 'Canvas', hint: hint('V') }] : []),
  ]);
  const ui = $derived(screen.ui);
  /** Wide screens line the list up in columns; narrower ones keep compact rows. */
  const wide = new MediaQuery(media('xl'));
  const columns = $derived(wide.current && !phone);
  /** The columns this view fills; a project page never shows the Project column. */
  const shownColumns = $derived(
    rowColumns(
      screen,
      screen.groups.flatMap((g) => g.rows),
      !screen.project,
    ),
  );
  /** A project page showing its notes in place of its tasks. */
  const notes = $derived(screen.project !== null && ui.pageTab === 'notes');
  /** A project's canvas: tasks and notes together, so the Tasks and Notes switch goes. */
  const canvas = $derived(screen.project !== null && ui.layout === 'canvas' && !phone);
  /** The layout shown: a saved Canvas is the list on pages with no canvas. */
  const layout = $derived<Layout>(ui.layout === 'canvas' && !canvas ? 'list' : ui.layout);

  /** What an empty view was looking for. */
  const MISSING: Record<ViewName, string> = {
    inbox: '',
    no_area: 'Every task here has a topic or an area.',
    in_progress: 'Nothing is in progress right now.',
    due_soon: 'Nothing open is due in the next week.',
  };

  /** Done and canceled start folded; the rest start open. */
  let unfolded = $state<Record<string, boolean>>({});
  const isOpen = (key: string) => unfolded[key] ?? !(key === 'done' || key === 'canceled');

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
  /** How rows group here: by frame only on a project's list, else by status in its place. */
  const groupedBy = $derived(ui.groupBy === 'frame' && !(screen.project && layout !== 'board') ? 'status' : ui.groupBy);

  /** View options: how rows group and where subtasks sit, each choice ticked. */
  const more = $derived<MenuItem[]>([
    {
      label: 'Group by status',
      radio: true,
      checked: groupedBy === 'status',
      onselect: () => ((ui.groupBy = 'status'), ui.save()),
    },
    {
      label: 'Group by priority',
      radio: true,
      checked: groupedBy === 'priority',
      onselect: () => ((ui.groupBy = 'priority'), ui.save()),
    },
    // A project's list can follow the frames on its canvas.
    ...(screen.project && layout !== 'board'
      ? [
          {
            label: 'Group by frame',
            radio: true,
            checked: groupedBy === 'frame',
            onselect: () => ((ui.groupBy = 'frame'), ui.save()),
          },
        ]
      : []),
    { separator: true },
    {
      label: 'Nest subtasks under parents',
      radio: true,
      checked: ui.subtasks === 'nested',
      onselect: () => ((ui.subtasks = 'nested'), ui.save()),
    },
    {
      label: 'Show subtasks separately',
      radio: true,
      checked: ui.subtasks === 'separate',
      onselect: () => ((ui.subtasks = 'separate'), ui.save()),
    },
  ]);
  /** One menu: how the list looks, then what to do with the topic showing. */
  const menu = $derived<MenuItem[]>([
    ...(canvas || notes ? [] : more),
    ...(screen.project && !(canvas || notes) ? [{ separator: true as const }] : []),
    ...(screen.project ? topicMenu(screen, screen.project) : []),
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

  function openTask(id: string) {
    ui.selected = id;
    ui.open = id;
  }

  /** Left on a subtask's row: select its parent and move focus there. */
  function toParent(task: Task) {
    if (!task.parent_id) return;
    ui.selected = task.parent_id;
    document.querySelector<HTMLElement>(`[data-task="${CSS.escape(task.parent_id)}"] .open`)?.focus();
  }

  /** ? shows or hides the keyboard hints; Left and Right fold the selected row's subtasks, as they do on a focused row. */
  function onkeydown(e: KeyboardEvent) {
    if (e.key === '?' && !phone && !e.defaultPrevented && plain(e) && !isTyping(e)) {
      if (ui.open || ui.palette || ui.adding !== null || ui.settings) return;
      ui.keyHints = !ui.keyHints;
      e.preventDefault();
      return;
    }
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    if (e.defaultPrevented || e.shiftKey || !plain(e) || isTyping(e)) return;
    if (layout !== 'list' && !phone) return;
    if (ui.open || ui.palette || ui.adding !== null || ui.settings) return;
    if (screen.foldSelected(e.key)) e.preventDefault();
  }

  /** Brings back the archived project being looked at. */
  function unarchiveShown() {
    const p = screen.project;
    if (!p) return;
    unarchiveProject(screen.session.replica, p);
    ui.say(`Brought back ${p.name}`);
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

<main class="list">
  <PageHeader title={screen.title} {breadcrumb}>
    {#snippet actions()}
      {#if screen.project && projectArchived(screen.project, screen.session.replica)}
        <Badge color="gray" variant="soft">Archived</Badge>
        {#if screen.project.archived_at != null}
          <Button size="sm" variant="ghost" onclick={unarchiveShown}>Unarchive</Button>
        {/if}
      {/if}
      {#if screen.project && !canvas}
        <SegmentedControl
          label="Show"
          size="sm"
          options={TABS}
          value={ui.pageTab}
          onchange={(tab) => (ui.pageTab = tab)}
        />
      {/if}
      {#if !phone && !notes}
        <SegmentedControl
          label="Layout"
          size="sm"
          options={LAYOUTS}
          value={layout}
          onchange={(next) => ((ui.layout = next), ui.save())}
        />
      {/if}
      {#if canvas}
        <Button size="sm" variant="ghost" onclick={tidy}>Arrange</Button>
        {#if !phone}<Button size="sm" shortcut={hint('C')} onclick={newTask}>New task</Button>{/if}
      {:else if !notes}
        {#if !phone}<Button size="sm" shortcut={hint('C')} onclick={newTask}>New task</Button>{/if}
      {:else if !phone}
        <Button size="sm" shortcut={hint('C')} onclick={newNote}>New note</Button>
      {/if}
      <Menu label={screen.project ? `Actions for ${screen.project.name}` : 'View options'} items={menu} align="end">
        {#snippet trigger(props)}
          <Button {...props as object} variant="ghost" size="sm">More</Button>
        {/snippet}
      </Menu>
    {/snippet}
    {#snippet below()}
      {#if screen.project}
        <TopicAreas {screen} topic={screen.project} />
      {:else}
        <div class="filters">
          <SegmentedControl label="Filter" size="sm" options={FILTERS} value={ui.view} onchange={(view) => ui.showView(view)} />
        </div>
      {/if}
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
  {:else if layout === 'board' && !phone}
    {#if screen.project}<div class="about">{#key screen.project.id}<ProjectHeader {screen} project={screen.project} />{/key}</div>{/if}
    <Board {screen} />
  {:else}
    {#snippet groups()}
      {#each screen.groups as group (group.key)}
        <ListGroup
          key={group.key}
          title={group.name}
          count={group.count}
          sticky
          bind:collapsed={() => !isOpen(group.key), (folded) => (unfolded[group.key] = !folded)}
        >
          {#snippet icon()}
            {#if group.status}<StatusIcon status={group.status} label="" />{/if}
            {#if group.priority !== undefined}<PriorityIcon priority={group.priority} label="" />{/if}
          {/snippet}
          {#each group.rows as row (row.task.id)}
            {@const parent = row.away ? screen.parentOf(row.task) : undefined}
            <TaskRow
              dragId={row.task.id}
              task={row.task}
              key={screen.key(row.task)}
              child={row.child}
              selected={ui.selected === row.task.id}
              labels={screen.labelsOf(row.task)}
              home={screen.project ? undefined : screen.homeOf(row.task)?.name}
              progress={screen.progressOf(row.task)}
              checklist={screen.checklistProgressOf(row.task)}
              time={screen.timeOf(row.task)}
              running={screen.timerOn(row.task.id) !== null}
              ontimer={() => toggleTimer(screen.session.replica, row.task.id, screen.session.replica.clock.now())}
              showSpace={screen.space === 'all'}
              now={screen.now}
              tree={ui.subtasks === 'nested'}
              expanded={row.kids ? !screen.folded.has(row.task.id) : undefined}
              ontoggle={(open) => screen.fold(row.task.id, !open)}
              onparent={() => toParent(row.task)}
              parent={parent ? { key: screen.key(parent), title: parent.title || 'Untitled' } : null}
              onopenparent={() => parent && openTask(parent.id)}
              onselect={() => (ui.selected = row.task.id)}
              onopen={() => (ui.open = row.task.id)}
              brief={phone}
              {columns}
            >
              {#snippet putAway()}<RowArchive {screen} task={row.task} />{/snippet}
            </TaskRow>
          {/each}
        </ListGroup>
      {/each}
    {/snippet}
    <div class="rows">
      {#if screen.project}{#key screen.project.id}<ProjectHeader {screen} project={screen.project} />{/key}{/if}
      <ListDrag onmove={moved}>
        {#if columns && screen.groups.length}
          <ListColumns columns={shownColumns}>{@render groups()}</ListColumns>
        {:else}
          {@render groups()}
        {/if}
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
          <EmptyState title="No tasks match" description={MISSING[ui.view]}>
            {#snippet action()}<Button onclick={() => ui.showView('inbox')}>Show all tasks</Button>{/snippet}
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
      {#if layout === 'canvas'}
        <span>Drag a card to move it, or one from the side to place it. Double-click opens it.</span>
        <span class="right"><Kbd keys="⌫" variant="outline" /> removes the selected links</span>
      {:else if layout === 'board'}
        <span>Drag a card to change its {ui.groupBy === 'priority' ? 'priority' : 'status'}. Done tasks stay on the list.</span>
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
  /* A narrow phone scrolls the filters sideways rather than squeeze them. */
  .filters {
    display: flex;
    overflow-x: auto;
  }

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
  }

  .rows {
    flex: 1;
    position: relative;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-bottom: var(--page-end, 0);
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
