// What comes in and goes out by the clipboard. Text is Markdown both ways:
// a note copied from an agent lands as headings and lists, and what's
// copied from here can be handed to one.

import { Fragment, Slice, type ResolvedPos } from 'prosemirror-model';
import type { EditorView } from 'prosemirror-view';
import { bareLink, safeUrl } from '../markdown';
import { marks, nodes, schema } from './schema';
import { readDoc, writeDoc } from './text';

/** Text as what it says in Markdown, to go in where the cursor is. */
export function sliceOf(text: string, $at: ResolvedPos, plain: boolean): Slice {
  const clean = text.replace(/\r\n?/g, '\n');
  if ($at.parent.type.spec.code) return new Slice(Fragment.from(clean ? schema.text(clean) : null), 0, 0);
  if (plain) {
    const lines = clean.split(/\n+/).map((l) => nodes.paragraph.create(null, l ? schema.text(l) : null));
    return new Slice(Fragment.from(lines), 1, 1);
  }
  let { content } = readDoc(clean);
  // Words from the middle of a line keep the spaces they came with.
  if (content.childCount === 1 && content.firstChild!.type === nodes.paragraph) {
    const [lead, tail] = [/^[ \t]*/.exec(clean)![0], clean.trim() ? /[ \t]*$/.exec(clean)![0] : ''];
    const space = (t: string) => Fragment.from(t ? schema.text(t) : null);
    content = Fragment.from(content.firstChild!.copy(space(lead).append(content.firstChild!.content).append(space(tail))));
  }
  const open = (n: typeof content.firstChild) => (n?.type === nodes.paragraph ? 1 : 0);
  return new Slice(content, open(content.firstChild), open(content.lastChild));
}

/** Words from inside one line as they are, and anything more as Markdown. */
export function textOf(slice: Slice): string {
  const { content } = slice;
  const only = content.childCount === 1 ? content.firstChild! : null;
  if (!only || !only.isTextblock) {
    const blocks = content.firstChild?.isBlock ? content : Fragment.from(nodes.paragraph.create(null, content));
    const whole = nodes.doc.contentMatch.matchFragment(blocks)?.validEnd ? blocks : null;
    return whole ? writeDoc(nodes.doc.create(null, whole)) : content.textBetween(0, content.size, '\n', leaf);
  }
  return only.textBetween(0, only.content.size, '\n', leaf);
}

const leaf = (n: { type: unknown }) => (n.type === nodes.hard_break ? '\n' : '');

/** Tags that say more than how text looked where it was copied. */
const MEANS = /<(h[1-6]|ul|ol|table|blockquote|a|strong|b|em|i|code|hr)\b/i;

/**
 * Pastes what ProseMirror would get wrong: an address over chosen words
 * links them, and text from an editor or a terminal comes with colors and
 * fonts but is only text, so its Markdown counts.
 */
export function paste(view: EditorView, e: ClipboardEvent): boolean {
  const text = e.clipboardData?.getData('text/plain') ?? '';
  const { from, to, empty, $from, $to } = view.state.selection;
  const href = safeUrl(text) ?? bareLink(text.trim());
  if (href && !empty && $from.sameParent($to) && $from.parent.isTextblock && !$from.parent.type.spec.code) {
    view.dispatch(view.state.tr.addMark(from, to, marks.link.create({ href })).scrollIntoView());
    return true;
  }
  const html = e.clipboardData?.getData('text/html') ?? '';
  if (!text || !html || html.includes('data-pm-slice') || MEANS.test(html)) return false;
  view.dispatch(view.state.tr.replaceSelection(sliceOf(text, $from, false)).scrollIntoView());
  return true;
}
