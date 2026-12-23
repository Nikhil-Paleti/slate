<script lang="ts">
  // The box a description is written in. Pictures can be pasted, dropped or
  // picked, and go in where the cursor is. Saves on leaving it or on ⌘↵.
  import { Button, TextField } from 'mica';
  import { flushSync } from 'svelte';
  import { pictureText } from '../lib/markdown';
  import { PICTURE_TYPES } from '../lib/pictures.svelte';
  import { usePictures } from '../lib/show-pictures.svelte';

  let {
    text,
    onsave,
    placeholder = 'Notes, in Markdown',
    maxMb = null,
    onkeydown,
  }: {
    text: string;
    onsave: (text: string) => void;
    placeholder?: string;
    /** The largest picture he set in Settings, or null for no limit. */
    maxMb?: number | null;
    /** Keys the box doesn't use itself, like Escape. */
    onkeydown?: (e: KeyboardEvent) => void;
  } = $props();

  const pictures = usePictures();
  // svelte-ignore state_referenced_locally
  let draft = $state(text);
  let error = $state('');
  let box = $state<HTMLTextAreaElement | null>(null);
  let picker = $state<HTMLInputElement>();
  /** The file window takes the focus, which isn't leaving the box. */
  let picking = false;
  let done = false;

  function save() {
    if (done || picking) return;
    done = true;
    onsave(draft);
    // Signed out, the next sync says so.
    void pictures?.saved(draft).then((any) => (any ? pictures.send() : undefined)).catch(() => {});
  }

  function add(files: File[]) {
    error = '';
    for (const file of files) {
      try {
        insert(pictureText(pictures!.add(file, maxMb), wordsFor(file.name)));
      } catch (e) {
        error = e instanceof Error ? e.message : String(e);
      }
    }
  }

  /** A name he gave says what it shows; a pasted one is always "image". */
  function wordsFor(name: string): string {
    const bare = name.replace(/\.\w+$/, '').replace(/[-_]+/g, ' ').trim();
    return !bare || bare === 'image' ? 'Picture' : bare;
  }

  /** Puts text where the cursor is, in place of what's selected. */
  function insert(words: string) {
    const at = box?.selectionStart ?? draft.length;
    const end = box?.selectionEnd ?? at;
    // The browser's own way keeps ⌘Z working; not every one has it.
    if (box && document.activeElement === box && document.execCommand?.('insertText', false, words)) return;
    draft = draft.slice(0, at) + words + draft.slice(end);
    const next = at + words.length;
    flushSync();
    box?.setSelectionRange(next, next);
  }

  const filesOf = (d: DataTransfer | null) => [...(d?.files ?? [])];

  function onpaste(e: ClipboardEvent) {
    // Text copied from a page or a document can bring a picture of itself along: the text is what he meant.
    if (!pictures || e.clipboardData?.types.includes('text/plain')) return;
    const files = filesOf(e.clipboardData);
    if (!files.length) return;
    e.preventDefault();
    add(files);
  }

  function ondragover(e: DragEvent) {
    if (pictures && e.dataTransfer?.types.includes('Files')) e.preventDefault();
  }

  function ondrop(e: DragEvent) {
    const files = filesOf(e.dataTransfer);
    if (!pictures || !files.length) return;
    e.preventDefault();
    add(files);
  }

  function pick() {
    picking = true;
    picker!.click();
  }

  function picked() {
    picking = false;
    box?.focus();
    const files = [...(picker!.files ?? [])];
    picker!.value = '';
    if (files.length) add(files);
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      save();
    } else onkeydown?.(e);
  }
</script>

<div class="field">
  <TextField
    multiline
    label="Description"
    hideLabel
    description="Markdown · ⌘↵ to save"
    {placeholder}
    {error}
    bind:value={draft}
    bind:ref={() => box, (el) => (box = el as HTMLTextAreaElement | null)}
    onblur={save}
    onfocus={() => (picking = false)}
    onkeydown={onkey}
    {onpaste}
    {ondragover}
    {ondrop}
    autofocus
  />
  {#if pictures}
    <!-- Pressing it keeps the cursor in the box, so the box isn't left. -->
    <Button variant="ghost" size="sm" onpointerdown={(e: PointerEvent) => e.preventDefault()} onmousedown={(e: MouseEvent) => e.preventDefault()} onclick={pick}>Add picture</Button>
    <input bind:this={picker} type="file" accept={PICTURE_TYPES.join(',')} multiple hidden onchange={picked} oncancel={picked} />
  {/if}
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
    align-items: flex-start;
    width: 100%;
  }

  /* The button's words, not its clear edge, line up with the text above. */
  .field > :global(.mica-button) {
    margin-left: calc(-1 * var(--mica-space-3));
  }
</style>
