<script lang="ts">
  // ⌘K: type to find any task in any space by key, title or the text in
  // it, archived ones last, or to run a
  // command. ↵ opens or runs, ⌘↵ (Ctrl+↵ off Apple) marks the task done,
  // ⌥↵ makes a new task from what's typed.
  import { CommandPalette, Icon, StatusIcon, type Command } from 'mica';
  import { setStatus } from '../lib/actions';
  import { hasPointer } from '../lib/keyboard.svelte';
  import { commands, searchTasks, taskText } from '../lib/palette';
  import type { Screen } from '../lib/screen.svelte';
  import { taskArchived } from '../lib/archive';
  import { isNote, type Task } from '../lib/types';
  import { isClosed } from '../lib/view';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);

  let query = $state('');

  /** Descriptions, checklists and time notes, read only while the palette is open. */
  const more = $derived(
    ui.palette ? taskText(replica.tasks.values(), replica.checkitems.values(), replica.timeentries.values()) : new Map<string, string>(),
  );
  const tasks = $derived([...replica.tasks.values()]);
  const moreOf = (t: Task) => more.get(t.id) ?? '';
  const found = $derived(
    searchTasks(
      tasks.filter((t) => !taskArchived(t, replica)),
      (i) => screen.key(i),
      query,
      20,
      moreOf,
    ),
  );
  /** Archived matches, listed after everything else. */
  const archived = $derived(
    searchTasks(
      tasks.filter((t) => taskArchived(t, replica)),
      (i) => screen.key(i),
      query,
      10,
      moreOf,
    ),
  );
  /** The task behind each task row, for its status icon. */
  const byId = $derived(new Map([...found, ...archived].map((f) => [`task-${f.task.id}`, f.task])));
  const all = $derived<Command[]>([
    // slate's own search decides which tasks match; the query in their
    // keywords keeps the palette's letter-by-letter filter from dropping them.
    ...[...found.map((f) => ({ ...f, group: 'Tasks' })), ...archived.map((f) => ({ ...f, group: 'Archived' }))].map(({ task, key, group }) => ({
      id: `task-${task.id}`,
      label: task.title || 'Untitled',
      detail: key,
      keywords: `${key} ${query}`,
      group,
      enterLabel: 'Open',
      run: () => open(task),
      // A note is nothing to finish: no Mark done.
      actions: isClosed(task) || isNote(task) ? [] : [{ modifier: 'mod' as const, label: 'Mark done', run: () => markDone(task) }],
    })),
    // A touch screen has no keys to press, so commands show none.
    ...commands(screen, (text) => (ui.adding = text), query).map((c) => (hasPointer() ? c : { ...c, keys: undefined })),
  ]);

  function open(task: Task) {
    if (screen.space !== 'all' && task.space_id && task.space_id !== screen.space) ui.showSpace(task.space_id);
    ui.selected = task.id;
    ui.open = task.id;
  }

  function markDone(task: Task) {
    const was = task.status;
    setStatus(replica, task, 'done');
    ui.say(`${screen.key(task)} marked done`, () => setStatus(replica, task, was));
  }

  /**
   * ⌥↵ makes a new task from what's typed, also when nothing matches and
   * the palette has no row to run, so it's caught before the palette sees it.
   */
  function onkeydown(e: KeyboardEvent) {
    if (!ui.palette || e.key !== 'Enter' || !e.altKey || !(e.target instanceof HTMLInputElement)) return;
    e.preventDefault();
    e.stopPropagation();
    const text = query.trim();
    ui.palette = false;
    ui.adding = text;
  }
</script>

<svelte:window onkeydowncapture={onkeydown} />

<CommandPalette
  bind:open={() => ui.palette, (v) => (ui.palette = v)}
  bind:query
  commands={all}
  groups={['Tasks', 'Create', 'Go to', 'Habits', 'View', 'Settings', 'Archived']}
  label="Search or jump"
  placeholder="Search tasks or type a command"
  labels={{ empty: hasPointer() ? 'Nothing matches. ⌥↵ makes it a new task.' : 'Nothing matches.' }}
  hints={hasPointer()}
>
  {#snippet icon(command)}
    {@const task = byId.get(command.id)}
    {#if task && isNote(task)}<Icon name="note" size="lg" />{:else if task}<StatusIcon status={task.status} />{/if}
  {/snippet}
</CommandPalette>
