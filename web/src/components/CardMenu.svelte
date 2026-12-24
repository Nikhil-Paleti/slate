<script lang="ts">
  // The More menu of an open task or note: its link and its id, the one
  // place the id shows, skipping a turn of one that repeats, then archiving and deleting it.
  import { Button, Icon, Menu, type MenuItem } from 'mica';
  import { remove, restore } from '../lib/actions';
  import { taskArchived } from '../lib/archive';
  import { quoted } from '../lib/names';
  import { toggleArchive } from '../lib/put-away';
  import { isRepeating, nextTurn, skipTurn, turnText } from '../lib/repeat';
  import type { Screen } from '../lib/screen.svelte';
  import { copyId, copyTaskLink } from '../lib/share';
  import type { Task } from '../lib/types';
  import { today } from '../lib/view';

  let {
    screen,
    task,
    size = 'sm',
    onclose,
  }: {
    screen: Screen;
    task: Task;
    size?: 'sm' | 'md';
    /** Puts the task away, making the change in the same move: the delete that closes it. */
    onclose: (also: () => void) => void;
  } = $props();
  const replica = $derived(screen.session.replica);
  /** One made before random ids that hasn't synced since has only its old one. */
  const id = $derived(task.short_id ?? task.old_id);
  /** Archived with its topic, space or parent: it comes back with that. */
  const goneWith = $derived(task.archived_at == null && taskArchived(task, replica));

  function drop() {
    const it = task;
    onclose(() => remove(replica, it));
    screen.ui.say(`Deleted ${quoted(it)}`, () => restore(replica, it));
  }

  /** The date after this turn, for one that can be skipped. */
  const next = $derived(isRepeating(task) ? nextTurn(task) : null);
  function skip(to: string) {
    const undo = skipTurn(replica, task);
    if (undo) screen.ui.say(`Skipped. ${quoted(task)} is back on ${turnText(to, today(screen.now))}`, undo);
  }

  const items = $derived<MenuItem[]>([
    ...(next
      ? [{ label: `Skip to ${turnText(next, today(screen.now))}`, icon: 'arrow-right' as const, onselect: () => skip(next) }, { separator: true as const }]
      : []),
    ...(id
      ? [
          { label: 'Copy link', icon: 'link' as const, onselect: () => void copyTaskLink(id).then(() => screen.ui.say('Copied the link')) },
          { label: 'Copy ID', icon: 'copy' as const, hint: id, onselect: () => void copyId(id).then(() => screen.ui.say(`Copied ${id}`)) },
          { separator: true as const },
        ]
      : []),
    ...(goneWith
      ? []
      : [
          {
            label: task.archived_at == null ? 'Archive' : 'Unarchive',
            icon: 'archive' as const,
            keys: ['E'],
            onselect: () => toggleArchive(screen, task),
          },
        ]),
    { label: 'Delete', icon: 'trash' as const, danger: true, onselect: drop },
  ]);
</script>

<Menu label="Actions for {quoted(task)}" {items} align="end">
  {#snippet trigger(props)}
    <Button {...props as object} variant="ghost" {size} label="More">
      {#snippet icon()}<Icon name="more" />{/snippet}
    </Button>
  {/snippet}
</Menu>
