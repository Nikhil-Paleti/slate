<script lang="ts">
  // A project's or an interest's notes: links, ideas and references that
  // aren't work to do. Tick, pin a link to the top, edit, make it a task or
  // remove it, either with undo.
  // Ticked notes fold under Done. Notes never show in task lists or the hours.
  import { Button, Checkbox, Icon, LinkChip, ListGroup, ListRow, Menu, TextField, type MenuItem } from 'mica';
  import { addNote, editNote, linkOf, notesOf, noteToTask, pinNote, removeNote, restoreNote, toggleNote, undoNoteToTask, type NoteOwner } from '../lib/notes';
  import type { Screen } from '../lib/screen.svelte';
  import type { Note } from '../lib/types';

  let { screen, owner }: { screen: Screen; owner: NoteOwner } = $props();
  const replica = $derived(screen.session.replica);
  const all = $derived(notesOf(replica.notes.values(), owner));
  const open = $derived(all.filter((n) => !n.done));
  const done = $derived(all.filter((n) => n.done));

  let text = $state('');
  let link = $state('');
  let linkError = $state('');
  /** The note being edited, and its words so far. */
  let editing = $state<string | null>(null);
  let editText = $state('');
  let editLink = $state('');
  let editError = $state('');

  function add(e: SubmitEvent) {
    e.preventDefault();
    if (linkOf(link) === null) {
      linkError = 'Only web links (http or https) can be saved.';
      return;
    }
    if (addNote(replica, owner, text, link, all)) {
      text = '';
      link = '';
      linkError = '';
    }
  }

  function save(e: SubmitEvent, n: Note) {
    e.preventDefault();
    if (!editNote(replica, n, editText, editLink)) {
      editError = 'Only web links (http or https) can be saved.';
      return;
    }
    editing = null;
  }

  function remove(n: Note) {
    removeNote(replica, n);
    screen.ui.say(`Removed “${n.text}”`, () => restoreNote(replica, n));
  }

  /** Where a note's task can go: its project's space, or the spaces its interest reaches (any space if none yet). */
  const taskSpaces = $derived.by(() => {
    if ('project_id' in owner) {
      const p = replica.projects.get(owner.project_id);
      return screen.spaces.filter((s) => s.id === p?.space_id);
    }
    const reach = screen.interestFacts.get(owner.interest_id)?.spaces ?? [];
    const in_ = screen.spaces.filter((s) => reach.includes(s.id));
    return in_.length ? in_ : screen.spaces;
  });

  function makeTask(n: Note, spaceId: string) {
    const id = noteToTask(replica, n, spaceId);
    if (!id) return;
    const space = screen.spaces.find((s) => s.id === spaceId);
    screen.ui.say(`Made “${n.text}” a task in ${space?.name ?? 'the backlog'}`, () => undoNoteToTask(replica, n, id));
  }

  function startEdit(n: Note) {
    editing = n.id;
    editText = n.text;
    editLink = n.url;
    editError = '';
  }

  function menuFor(n: Note): MenuItem[] {
    return [
      ...(n.url ? [{ label: n.pinned ? 'Unpin' : 'Pin to top', onselect: () => pinNote(replica, n, !n.pinned) }] : []),
      { label: 'Edit', onselect: () => startEdit(n) },
      ...taskSpaces.map((sp) => ({
        label: taskSpaces.length > 1 ? `Make it a task in ${sp.name}` : 'Make it a task',
        onselect: () => makeTask(n, sp.id),
      })),
      { separator: true as const },
      { label: 'Remove', danger: true, onselect: () => remove(n) },
    ];
  }

  /** Enter in either box sends its form: two boxes and no submit button don't on their own. */
  function enter(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (e.key !== 'Enter' || e.isComposing || !(t instanceof HTMLInputElement)) return;
    e.preventDefault();
    t.form?.requestSubmit();
  }

  function leave(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    editing = null;
  }
</script>

{#snippet row(n: Note)}
  {#if editing === n.id}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <form class="edit" onsubmit={(e) => save(e, n)} onkeydown={(e) => (leave(e), enter(e))}>
      <TextField size="sm" label="Note text" hideLabel bind:value={editText} />
      <TextField size="sm" label="Note link" hideLabel placeholder="Link (optional)" bind:value={editLink} error={editError || undefined} />
      <div class="buttons">
        <Button size="sm" variant="ghost" onclick={() => (editing = null)}>Cancel</Button>
        <Button size="sm" variant="primary" type="submit">Save</Button>
      </div>
    </form>
  {:else}
    <ListRow size="sm" class="note" muted={n.done}>
      {#snippet leading()}
        <Checkbox shape="round" aria-label={n.text} checked={n.done} onchange={() => toggleNote(replica, n)} />
      {/snippet}
      <span class="text">{n.text}</span>
      {#snippet end()}
        {#if n.url}<LinkChip size="sm" href={n.url} />{/if}
        <Menu label="Actions for {n.text}" items={menuFor(n)} align="end">
          {#snippet trigger(props)}
            <Button {...props as object} variant="ghost" size="sm" label="More for {n.text}">
              {#snippet icon()}<Icon name="more" size="sm" />{/snippet}
            </Button>
          {/snippet}
        </Menu>
      {/snippet}
    </ListRow>
  {/if}
{/snippet}

<section class="notes">
  <ListGroup title="Notes" count={open.length} collapsible={false}>
    {#each open as n (n.id)}{@render row(n)}{/each}
  </ListGroup>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <form class="add" onsubmit={add} onkeydown={enter}>
    <TextField size="sm" label="New note" hideLabel placeholder="Add a note" bind:value={text} />
    <TextField
      size="sm"
      label="New note's link"
      hideLabel
      placeholder="Link (optional)"
      bind:value={link}
      error={linkError || undefined}
    />
  </form>
  {#if done.length}
    <ListGroup title="Done" count={done.length} collapsed>
      {#each done as n (n.id)}{@render row(n)}{/each}
    </ListGroup>
  {/if}
</section>

<style>
  .notes,
  .edit {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  .add {
    display: grid;
    grid-template-columns: 3fr 2fr;
    gap: var(--mica-space-2);
  }

  .buttons {
    display: flex;
    gap: var(--mica-space-2);
    justify-content: flex-end;
  }

  .text {
    overflow-wrap: anywhere;
  }
</style>
