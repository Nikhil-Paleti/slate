<script lang="ts">
  // A space's or a topic's description, across the page under its name: the
  // place for what it is and the links to keep at hand. A long one folds to a
  // few lines, with Show more, so the cards stay on the first screen. It
  // opens by itself while the text is being written.
  import { Button } from 'mica';
  import PageText from './PageText.svelte';

  let {
    of,
    text,
    onsave,
    name,
    fixed = false,
  }: {
    /** The id of the space or topic. */
    of: string;
    text: string;
    /** `of` again, since the last of it can be saved as another page takes this one's place. */
    onsave: (text: string, of: string) => void;
    /** Whose it is, for a screen reader. */
    name: string;
    /** The page under it doesn't scroll (a board, a canvas), so a long one scrolls by itself. */
    fixed?: boolean;
  } = $props();

  let open = $state(false);
  /** Folded, some of it doesn't show. */
  let long = $state(false);

  /** Looks again when the text, its width or a picture in it changes. */
  function measure(section: HTMLElement) {
    if (open) return;
    const see = () => {
      const words = section.querySelector<HTMLElement>('.mica-prose');
      // While he writes it's open, and says nothing about how it folds.
      if (words?.matches(':focus, :focus-within')) return;
      long = !!words && words.scrollHeight > words.clientHeight + 1;
    };
    see();
    const size = new ResizeObserver(see);
    size.observe(section);
    const words = new MutationObserver(see);
    words.observe(section, { childList: true, subtree: true, characterData: true });
    section.addEventListener('load', see, true);
    // Not at once: taking the page away moves the focus too.
    let frame = 0;
    const left = () => (frame = requestAnimationFrame(see));
    section.addEventListener('focusout', left);
    return () => {
      cancelAnimationFrame(frame);
      size.disconnect();
      words.disconnect();
      section.removeEventListener('load', see, true);
      section.removeEventListener('focusout', left);
    };
  }
</script>

<section class="about" class:folded={!open} class:fixed aria-label="About {name}" {@attach measure}>
  <PageText {of} {text} {onsave} picker={false} placeholder="What it’s for, and links to keep at hand" />
  {#if long || open}
    <Button variant="ghost" size="sm" aria-expanded={open} onclick={() => (open = !open)}>{open ? 'Show less' : 'Show more'}</Button>
  {/if}
</section>

<style>
  .about {
    padding: var(--mica-space-1) 0 var(--mica-space-2);
  }

  /* Six lines. A picture counts as one line, so the height has an end too.
     What has the keyboard's focus, the text being written or a link past the
     fold, opens it. */
  .folded :global(.mica-prose:not(:focus-visible, :has(:focus-visible))) {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 6;
    line-clamp: 6;
    max-height: 12lh;
    overflow: hidden;
  }

  .fixed {
    max-height: 40vh;
    overflow-y: auto;
  }

  /* Being written, it's open already. */
  .folded:has(:global([contenteditable='true']:focus)) > :global(.mica-button) {
    display: none;
  }

  /* The button's words, not its clear edge, line up with the text above. */
  .about > :global(.mica-button) {
    margin-left: calc(-1 * var(--mica-space-3));
  }
</style>
