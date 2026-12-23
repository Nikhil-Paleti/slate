<script lang="ts">
  // The panel on the right that opens a task: a mica SidePanel, beside the
  // list on wide screens and over it on narrower ones (the whole screen on
  // phones). TaskBody is the task itself.
  import { Badge, Icon, SidePanel, StatusIcon } from 'mica';
  import { taskArchived } from '../lib/archive';
  import { focusPanel } from '../lib/panel';
  import type { Screen } from '../lib/screen.svelte';
  import { titleOf } from '../lib/names';
  import { isNote, type Task } from '../lib/types';
  import ArchiveButton from './ArchiveButton.svelte';
  import CardMenu from './CardMenu.svelte';
  import TaskBody from './TaskBody.svelte';

  let { screen, task }: { screen: Screen; task: Task } = $props();
  const ui = $derived(screen.ui);
  const kind = $derived(isNote(task) ? 'Note' : 'Task');
  const topic = $derived(screen.topicOf(task));
  /** Archived itself or with its parent, topic or space. */
  const archived = $derived(taskArchived(task, screen.session.replica));

  let body: HTMLElement | undefined = $state();
  /** The panel closes itself (Escape, the scrim, its close button); the task goes once it has gone. */
  let open = $state(true);

  // The panel takes focus when it opens; moving to another task (its
  // parent, a subtask) puts focus back on it, so Escape and the screen
  // reader land here. Beside the list it leaves focus on the list. A change
  // to the same task leaves focus where it is.
  const id = $derived(task.id);
  $effect(() => {
    void id;
    open = true;
    focusPanel(body);
  });

  function close(also?: () => void) {
    ui.open = null;
    also?.();
  }
</script>

<SidePanel
  bind:open
  label="{kind}: {titleOf(task)}"
  width="var(--panel-width)"
  padded={false}
  class="task-panel"
  onclose={() => {
    if (ui.open === task.id) close();
  }}
>
  {#snippet header()}
    {#if task.status}<StatusIcon status={task.status} />{:else}<Icon name="note" size="lg" />{/if}
    <span class="where">{topic ? `${kind} · ${topic.name}` : kind}</span>
    {#if archived}<Badge color="gray" variant="soft">Archived</Badge>{/if}
  {/snippet}
  {#snippet actions()}
    <ArchiveButton {screen} {task} />
    <CardMenu {screen} {task} onclose={close} />
  {/snippet}

  <TaskBody {screen} {task} bind:ref={body} />
</SidePanel>

<style>
  .where {
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
