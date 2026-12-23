<script lang="ts">
  // Markdown as it reads, with task lists that tick: a tick changes that one
  // box in the text and hands the text back to be saved, like an edit.
  import 'mica/prose.css';
  import { tick } from 'svelte';
  import { renderMarkdown, setTick } from '../lib/markdown';
  import { showPictures, usePictures } from '../lib/show-pictures.svelte';

  let { text, onchange, large = false }: { text: string; onchange: (text: string) => void; large?: boolean } = $props();
  const html = $derived(renderMarkdown(text, true));
  const pictures = usePictures();

  async function ontick(e: Event & { currentTarget: HTMLElement }) {
    const box = e.target as HTMLInputElement;
    const { line } = box.dataset;
    if (!line) return;
    const all = e.currentTarget;
    const focused = document.activeElement === box;
    onchange(setTick(text, Number(line), box.checked));
    // The text is drawn anew, so the keyboard goes back to the same box.
    await tick();
    if (focused) all.querySelector<HTMLElement>(`[data-line="${line}"]`)?.focus({ preventScroll: true });
  }
</script>

<!-- Safe: renderMarkdown escapes everything and adds only its own tags. -->
<div class={['mica-prose md', large && 'large']} onchange={ontick} {@attach showPictures(pictures, html)}>{@html html}</div>

<style>
  .md {
    width: 100%;
  }
</style>
