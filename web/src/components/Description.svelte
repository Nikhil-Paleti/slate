<script lang="ts">
  // A topic's or a space's description, in full as Markdown, with a
  // button to edit it. Saves on leaving the box or on ⌘↵; Escape keeps the
  // text as it was.
  import { Button } from 'mica';
  import Markdown from './Markdown.svelte';
  import MarkdownField from './MarkdownField.svelte';

  let { text, onsave, placeholder = 'Notes, in Markdown' }: { text: string; onsave: (text: string) => void; placeholder?: string } = $props();
  let editing = $state(false);

  function save(draft: string) {
    // Escape leaves the box too, and keeps the text as it was.
    if (!editing) return;
    editing = false;
    if (draft !== text) onsave(draft);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      editing = false;
    }
  }
</script>

<div class="description">
  {#if editing}
    <MarkdownField {text} onsave={save} {placeholder} {onkeydown} />
  {:else if text.trim()}
    <Markdown {text} onchange={onsave} />
    <Button variant="ghost" size="sm" onclick={() => (editing = true)}>Edit description</Button>
  {:else}
    <Button variant="ghost" size="sm" onclick={() => (editing = true)}>Add a description…</Button>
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
</style>
