<script lang="ts">
  // A project's or an interest's description, in full as Markdown, with a
  // button to edit it. Saves on leaving the box or on ⌘↵; Escape keeps the
  // text as it was.
  import { Button, TextField } from 'mica';
  import Markdown from './Markdown.svelte';

  let { text, onsave, placeholder = 'Notes, in Markdown' }: { text: string; onsave: (text: string) => void; placeholder?: string } = $props();
  let editing = $state(false);
  let draft = $state('');

  function edit() {
    draft = text;
    editing = true;
  }

  function save() {
    if (!editing) return;
    editing = false;
    if (draft !== text) onsave(draft);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      save();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      editing = false;
    }
  }
</script>

<div class="description">
  {#if editing}
    <TextField
      multiline
      label="Description"
      hideLabel
      description="Markdown · ⌘↵ to save"
      {placeholder}
      class="md-edit"
      bind:value={draft}
      onblur={save}
      {onkeydown}
      autofocus
    />
  {:else if text.trim()}
    <Markdown {text} onchange={onsave} />
    <Button variant="ghost" size="sm" onclick={edit}>Edit description</Button>
  {:else}
    <Button variant="ghost" size="sm" onclick={edit}>Add a description…</Button>
  {/if}
</div>

<style>
  .description {
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
  }

  /* The button's words, not its clear edge, line up with the text above. */
  .description > :global(.mica-button) {
    margin-left: calc(-1 * var(--mica-space-3));
  }

  .description > :global(.md-edit) {
    width: 100%;
  }
</style>
