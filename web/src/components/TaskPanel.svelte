<script lang="ts">
  // The panel on the right that opens a task: a mica SidePanel, beside the
  // list on wide screens and over it on narrower ones (the whole screen on
  // phones). TaskBody is the task itself.
  import { Badge, Button, Icon, SidePanel, StatusIcon } from 'mica';
  import { taskArchived } from '../lib/archive';
  import { focusPanel } from '../lib/panel';
  import type { Screen } from '../lib/screen.svelte';
  import { copyTaskLink } from '../lib/share';
  import type { Task } from '../lib/types';
  import ArchiveButton from './ArchiveButton.svelte';
  import TaskBody from './TaskBody.svelte';

  let { screen, task }: { screen: Screen; task: Task } = $props();
  const ui = $derived(screen.ui);
  const key = $derived(screen.key(task));
  const topic = $derived(screen.topicOf(task));
  /** Archived itself or with its parent, topic or space. */
  const archived = $derived(taskArchived(task, screen.session.replica));

  let copied = $state(false);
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

  async function copyLink() {
    await copyTaskLink(key);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

<SidePanel
  bind:open
  label="{key} {task.title}"
  width="var(--panel-width)"
  padded={false}
  class="task-panel"
  onclose={() => {
    if (ui.open === task.id) close();
  }}
>
  {#snippet header()}
    {#if task.status}<StatusIcon status={task.status} />{:else}<Icon name="note" size="lg" />{/if}
    <span class="id mono">{key}</span>
    {#if topic}<span class="where">· {topic.name}</span>{/if}
    {#if archived}<Badge color="gray" variant="soft">Archived</Badge>{/if}
  {/snippet}
  {#snippet actions()}
    <ArchiveButton {screen} {task} />
    <Button variant="ghost" size="sm" onclick={copyLink}>{copied ? 'Copied' : 'Copy link'}</Button>
  {/snippet}

  <TaskBody {screen} {task} onclose={close} bind:ref={body} />
</SidePanel>

<style>
  .id {
    font-size: var(--mica-font-size-xs);
    font-weight: 500;
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
  }

  .where {
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
