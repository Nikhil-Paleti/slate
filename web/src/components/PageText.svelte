<script lang="ts">
  // A description or a note, written right on the page: it always shows as
  // it reads, and a click puts the cursor in it. Markdown is what's stored,
  // and typing its marks makes headings, lists and bold. It saves by itself,
  // and an edit from an agent or another device comes in as he types.
  // Pictures can be pasted, dropped or picked.
  import 'mica/prose.css';
  import '../styles/markdown.css';
  import 'prosemirror-view/style/prosemirror.css';
  import 'prosemirror-gapcursor/style/gapcursor.css';
  import { Button } from 'mica';
  import { gapCursor } from 'prosemirror-gapcursor';
  import { history } from 'prosemirror-history';
  import { EditorState, Plugin, TextSelection } from 'prosemirror-state';
  import { Decoration, DecorationSet, EditorView } from 'prosemirror-view';
  import { onMount, untrack } from 'svelte';
  import { PICTURE_TYPES } from '../lib/pictures.svelte';
  import { usePictures } from '../lib/show-pictures.svelte';
  import { show, Versions } from '../lib/write/arrive';
  import { colors } from '../lib/write/colors';
  import { drawn } from '../lib/write/drawn';
  import { typing } from '../lib/write/keys';
  import { autoLinks } from '../lib/write/links';
  import { sourceMarks } from '../lib/write/sources';
  import { paste, sliceOf, textOf } from '../lib/write/paste';
  import { pieces } from '../lib/write/pieces.svelte';
  import { nodes } from '../lib/write/schema';
  import { evenTables } from '../lib/write/tables';
  import { keepText, readDoc, writeDoc } from '../lib/write/text';

  let {
    of,
    text,
    onsave,
    placeholder,
    label = 'Description',
    large = false,
    picker: withPicker = true,
    live = false,
  }: {
    /** The id of what it describes. For another one, make this anew with {#key}. */
    of: string;
    text: string;
    onsave: (text: string, of: string) => void;
    /** Shown while there's no text. */
    placeholder: string;
    label?: string;
    large?: boolean;
    /** Has a button to pick a picture. Without it they can still be pasted and dropped. */
    picker?: boolean;
    /** Saves with every change, for a form whose button may be pressed right after. */
    live?: boolean;
  } = $props();

  /** Saves once he stops for this long, and while he goes on, this often. */
  const PAUSE_MS = 1000;
  const LONGEST_MS = 10_000;

  const pictures = usePictures();
  let place: HTMLElement;
  let picker = $state<HTMLInputElement>();
  let error = $state('');
  let view: EditorView | undefined;

  // Saving can come as this goes away, when the props are already the next one's.
  const { id, save, first } = untrack(() => ({ id: of, save: onsave, first: text }));
  /** The text as last saved or shown, and how writeDoc puts the page it makes. */
  let kept = { text: first, page: '' };
  const versions = new Versions(first);
  let typed = 0;
  let unsavedSince = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  /** The page as Markdown now, with what he didn't touch as it was. */
  function written(): { text: string; page: string } {
    const page = writeDoc(view!.state.doc);
    return { text: keepText(kept.text, kept.page, page), page };
  }

  function saveNow() {
    clearTimeout(timer);
    if (!view || !unsavedSince) return;
    unsavedSince = 0;
    const now = written();
    const changed = now.text !== kept.text;
    kept = now;
    if (!changed) return;
    versions.add(now.text, Date.now());
    save(now.text, id);
    // Signed out, the next sync says so.
    void pictures?.saved(now.text).then((any) => (any ? pictures.send() : undefined)).catch(() => {});
  }

  function saveSoon() {
    const now = Date.now();
    unsavedSince ||= now;
    if (live) return saveNow();
    clearTimeout(timer);
    timer = setTimeout(() => (view?.composing ? saveSoon() : saveNow()), Math.max(0, Math.min(PAUSE_MS, unsavedSince + LONGEST_MS - now)));
  }

  /** The text changed somewhere else. */
  function arrived(theirs: string) {
    if (!view || theirs === kept.text) return;
    // Mid-letter in Japanese, say, the page can't change under him.
    if (view.composing) return void view.dom.addEventListener('compositionend', () => setTimeout(() => arrived(text)), { once: true });
    const now = Date.now();
    const next = versions.settle(written().text, theirs, { unsaved: !!unsavedSince, typed, now });
    versions.add(theirs, now);
    const want = readDoc(next);
    let state = view.state;
    const tr = show(state, want).setMeta('arrived', true);
    if (writeDoc(tr.doc) !== writeDoc(want)) tr.replaceWith(0, tr.doc.content.size, want.content);
    view.dispatch(tr);
    clearTimeout(timer);
    unsavedSince = 0;
    kept = { text: theirs, page: writeDoc(readDoc(theirs)) };
    if (next !== theirs) {
      unsavedSince = now;
      saveNow();
    }
  }

  $effect(() => {
    const now = text;
    untrack(() => arrived(now));
  });

  const openLink = (href: string) => void window.open(href, '_blank', 'noopener,noreferrer');

  const filesOf = (d: DataTransfer | null) => [...(d?.files ?? [])];

  /** Puts pictures where the cursor is, or where they were dropped. */
  function add(files: File[], at?: number) {
    error = '';
    for (const file of files) {
      try {
        const picture = nodes.picture.create({ file: pictures!.add(file), alt: wordsFor(file.name) });
        const tr = view!.state.tr;
        if (at !== undefined) tr.setSelection(TextSelection.near(tr.doc.resolve(at)));
        at = undefined;
        view!.dispatch(tr.replaceSelectionWith(picture, false).scrollIntoView());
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

  function picked() {
    const files = [...(picker!.files ?? [])];
    picker!.value = '';
    view?.focus();
    if (files.length) add(files);
  }

  const hint = new Plugin({
    props: {
      decorations: ({ doc }) =>
        doc.childCount === 1 && doc.firstChild!.type === nodes.paragraph && !doc.firstChild!.childCount
          ? DecorationSet.create(doc, [Decoration.node(0, doc.content.size, { class: 'hint', 'data-hint': placeholder })])
          : null,
    },
  });

  onMount(() => {
    view = new EditorView(place, {
      state: EditorState.create({
        doc: readDoc(first),
        plugins: [hint, sourceMarks, autoLinks, evenTables, drawn, colors, ...typing({ leave: () => view!.dom.blur(), openLink }), history(), gapCursor()],
      }),
      nodeViews: pieces(pictures),
      attributes: () => ({ class: `mica-prose${large ? ' large' : ''}`, role: 'textbox', 'aria-multiline': 'true', 'aria-label': label, 'aria-placeholder': placeholder }),
      dispatchTransaction(tr) {
        view!.updateState(view!.state.apply(tr));
        if (!tr.docChanged || tr.getMeta('arrived')) return;
        typed = Date.now();
        saveSoon();
      },
      clipboardTextParser: sliceOf,
      clipboardTextSerializer: textOf,
      handlePaste(v, e) {
        // Text copied from a page or a document can bring a picture of itself along: the text is what he meant.
        const files = pictures && !e.clipboardData?.types.includes('text/plain') ? filesOf(e.clipboardData) : [];
        if (!files.length) return paste(v, e);
        add(files);
        return true;
      },
      handleDrop(v, e) {
        const files = pictures ? filesOf(e.dataTransfer) : [];
        if (!files.length) return false;
        add(files, v.posAtCoords({ left: e.clientX, top: e.clientY })?.pos);
        return true;
      },
      handleClick(_, __, e) {
        const link = (e.target as HTMLElement).closest?.('a[href]');
        if (!link || e.button || e.shiftKey) return false;
        openLink(link.getAttribute('href')!);
        return true;
      },
      handleDOMEvents: { blur: () => (saveNow(), false) },
    });
    kept.page = writeDoc(view.state.doc);
    // A tab that's closed or put away may not come back.
    const away = () => document.visibilityState === 'hidden' && saveNow();
    document.addEventListener('visibilitychange', away);
    window.addEventListener('pagehide', saveNow);
    return () => {
      saveNow();
      document.removeEventListener('visibilitychange', away);
      window.removeEventListener('pagehide', saveNow);
      view?.destroy();
      view = undefined;
    };
  });

  /** A click under the last line goes on from there, past a table or code too. */
  function below(e: MouseEvent) {
    if (!view || e.button || (e.target !== view.dom && e.target !== e.currentTarget)) return;
    const last = view.dom.lastElementChild;
    if (!last || e.clientY <= last.getBoundingClientRect().bottom) return;
    e.preventDefault();
    const { doc, tr } = view.state;
    if (!doc.lastChild!.isTextblock || doc.lastChild!.type.spec.code) tr.insert(doc.content.size, nodes.paragraph.create());
    view.dispatch(tr.setSelection(TextSelection.atEnd(tr.doc)).scrollIntoView());
    view.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || !view?.hasFocus()) return;
    view.dom.blur();
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="page-text" {onkeydown} onmousedown={below}>
  <div bind:this={place}></div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if pictures && withPicker}
    <!-- Pressing it keeps the cursor in the text. -->
    <Button
      variant="ghost"
      size="sm"
      onpointerdown={(e: PointerEvent) => e.preventDefault()}
      onmousedown={(e: MouseEvent) => e.preventDefault()}
      onclick={() => picker!.click()}>Add picture</Button
    >
    <input bind:this={picker} type="file" accept={PICTURE_TYPES.join(',')} multiple hidden onchange={picked} />
  {/if}
</div>

<style>
  .page-text {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
    align-items: flex-start;
    width: 100%;
    cursor: text;
  }

  .page-text > div {
    width: 100%;
  }

  /* There while he writes. Its room is kept, so nothing under it moves; the words, not its clear edge, line up with the text. */
  .page-text > :global(.mica-button) {
    margin-left: calc(-1 * var(--mica-space-3));
  }
  .page-text:not(:focus-within) > :global(.mica-button) {
    visibility: hidden;
  }

  .error {
    margin: 0;
    color: var(--mica-error);
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
  }

  .page-text :global(.ProseMirror) {
    outline: none;
    caret-color: var(--mica-primary);
  }

  .page-text :global(.ProseMirror .hint::before) {
    content: attr(data-hint);
    float: left;
    height: 0;
    color: var(--mica-on-surface-variant);
    pointer-events: none;
  }

  .page-text :global(.ProseMirror pre) {
    white-space: pre;
  }

  .page-text :global(.ProseMirror a) {
    cursor: pointer;
  }

  .page-text :global(.ProseMirror-selectednode) {
    outline: 2px solid var(--mica-primary);
  }

  .page-text :global(.ProseMirror-gapcursor::after) {
    border-top-color: var(--mica-on-surface);
  }

  /* A block of code says its language over the code, and keeps saying it as long lines scroll. */
  .page-text :global(.language) {
    position: sticky;
    left: 0;
    width: fit-content;
    margin-bottom: var(--mica-space-1);
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-label-medium);
    letter-spacing: var(--mica-tracking-label-medium);
    white-space: normal;
  }
  .page-text :global(.ProseMirror pre > code) {
    display: block;
  }

  /* Math is drawn, and shows its source while he's in it. */
  .page-text :global(.hidden),
  .page-text :global(.drawn-block:not(.open) > pre),
  .page-text :global(.drawn-block:is(.open, .wrong) > .figure),
  .page-text :global(.drawn-block:not(.wrong) > .error),
  .page-text :global(.drawn-block.open > .error) {
    display: none;
  }
  .page-text :global(.drawn-block.wrong > pre) {
    display: block;
  }
  .page-text :global(.source .math),
  .page-text :global(.math.source),
  .page-text :global(.math .source) {
    font-family: var(--mica-font-mono);
  }
  .page-text :global(.drawn),
  .page-text :global(.figure) {
    cursor: pointer;
  }
  .page-text :global(.figure) {
    margin: var(--mica-space-2) 0;
    overflow: auto hidden;
  }
  .page-text :global(.drawn.wrong) {
    color: var(--mica-error);
    font-family: var(--mica-font-mono);
  }

  .page-text :global(.definition) {
    color: var(--mica-on-surface-variant);
  }

  /* An item's own text is one with it, as it is where nobody writes. */
  .page-text :global(li > p:first-child),
  .page-text :global(li > div > p:first-child) {
    margin: 0;
  }
  .page-text :global(li > div > :is(ul, ol)) {
    margin-top: var(--mica-space-1);
  }

  /* The box hangs where a bullet does, so its text lines up with the other items'. */
  .page-text :global(li.task) {
    position: relative;
    margin-left: 0;
  }
  .page-text :global(li.task > input[type='checkbox']) {
    position: absolute;
    left: calc(-1 * var(--mica-space-5));
    /* As tall a line as the text has, for the box to be in the middle of. */
    font: inherit;
    top: calc((1lh - 14px) / 2);
    margin: 0;
    cursor: pointer;
  }

  /* An empty cell still has room to click in. */
  .page-text :global(:is(th, td)) {
    min-width: 4ch;
  }
</style>
