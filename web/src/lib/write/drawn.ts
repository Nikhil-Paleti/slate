// Math, diagrams and [^1] on the page show drawn, and as their source while the cursor
// is in them. The page itself always holds the source.

import type { Node } from 'prosemirror-model';
import { Plugin, PluginKey, Selection, TextSelection, type Command, type EditorState } from 'prosemirror-state';
import { Decoration, DecorationSet, type EditorView, type NodeView, type NodeViewConstructor } from 'prosemirror-view';
import { drawDiagram } from '../draw-diagram';
import { drawMath } from '../draw-math';
import CodeLanguage from '../../components/CodeLanguage.svelte';
import { withLanguage } from '../languages';
import { noteKey, readInline } from '../markdown';
import { BlockField } from './field.svelte';
import { isSource, marks, nodes } from './schema';

/** What draws a block of code that isn't shown as code. */
type Draw = (el: HTMLElement, source: string) => Promise<string | null>;
const DRAW = new Map<unknown, Draw>([
  ['math', (el, tex) => drawMath(el, tex, true)],
  ['mermaid', drawDiagram],
]);
const drawOf = (n: Node): Draw | null => (n.type === nodes.code_block ? (DRAW.get(n.attrs.info) ?? null) : null);

/** Whether he's writing: when he isn't, all of it is drawn. */
const writing = new PluginKey<boolean>('writing');

interface Source {
  from: number;
  to: number;
  text: string;
  isMath: boolean;
}

/** Where math and footnotes in the lines are, from their first letter to past their last. */
function sourcesIn(state: EditorState): Source[] {
  const out: Source[] = [];
  state.doc.descendants((n, pos) => {
    if (!isSource(n)) return !n.isTextblock || n.childCount > 0;
    const isMath = !!marks.math.isInSet(n.marks);
    // Two footnotes side by side are one text.
    for (const m of n.text!.matchAll(isMath ? /[^]+/g : /\[\^[^\]]+\]|[^]+/g)) {
      const last = out.at(-1);
      const from = pos + m.index;
      // Part of it can be bold.
      if (last?.to === from && last.isMath === isMath && !whole(last)) (last.to += m[0].length), (last.text += m[0]);
      else out.push({ from, to: from + m[0].length, text: m[0], isMath });
    }
    return false;
  });
  return out;
}

const whole = ({ text, isMath }: Source): boolean => (isMath ? readInline(text)[0]?.kind === 'math' : text.endsWith(']'));

/** What number each footnote has: they're counted as the text gets to them, as GitHub does. */
function numbersOf(state: EditorState, sources: Source[]): Map<string, number> {
  const out = new Map<string, number>();
  const add = (label: string) => void (out.has(noteKey(label)) || out.set(noteKey(label), out.size + 1));
  for (const s of sources) if (!s.isMath) add(s.text.slice(2, -1));
  // Then those that nothing leads to yet.
  state.doc.descendants((n) => void (n.type === nodes.footnote && add(n.attrs.label as string)));
  return out;
}

/** Math as it's drawn in a line, or a footnote's number. */
function widget(text: string, number: number | null): (view: EditorView) => HTMLElement {
  return (view) => {
    const el = document.createElement(number ? 'sup' : 'span');
    el.className = 'drawn';
    const [math] = number ? [] : readInline(text);
    if (number) el.textContent = String(number);
    else if (math?.kind === 'math') void drawMath(el, math.tex, math.large).then((wrong) => mark(el, wrong));
    el.addEventListener('mousedown', (e) => {
      if (e.button) return;
      e.preventDefault();
      view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, view.posAtDOM(el, 0) + text.length)));
      view.focus();
    });
    return el;
  };
}

/** Says what's wrong with what couldn't be drawn. */
function mark(el: HTMLElement, wrong: string | null): void {
  el.classList.toggle('wrong', !!wrong);
  el.title = wrong ?? '';
}

export const drawn = new Plugin<boolean>({
  key: writing,
  state: { init: () => false, apply: (tr, was) => (tr.getMeta(writing) as boolean | undefined) ?? was },
  props: {
    decorations(state) {
      const { from, to } = state.selection;
      const isIn = writing.getState(state);
      const out: Decoration[] = [];
      /** How often each has come up, so one that only moved isn't drawn again. */
      const times = new Map<string, number>();
      const sources = sourcesIn(state);
      const numbers = numbersOf(state, sources);
      for (const m of sources) {
        if (isIn && from <= m.to && to >= m.from) out.push(Decoration.inline(m.from, m.to, { class: 'source' }));
        else {
          const n = times.get(m.text) ?? 0;
          times.set(m.text, n + 1);
          const number = m.isMath ? null : numbers.get(noteKey(m.text.slice(2, -1)))!;
          out.push(Decoration.widget(m.from, widget(m.text, number), { side: -1, key: `${n} ${number} ${m.text}`, ignoreSelection: true, marks: [] }), Decoration.inline(m.from, m.to, { class: 'hidden' }));
        }
      }
      state.doc.descendants((n, pos) => {
        if (n.type === nodes.footnote) out.push(Decoration.node(pos, pos + n.nodeSize, { 'data-n': String(numbers.get(noteKey(n.attrs.label as string))) }));
        // One with nothing in it has nothing to draw.
        if (drawOf(n) && (!n.textContent.trim() || (isIn && from <= pos + n.nodeSize && to >= pos))) out.push(Decoration.node(pos, pos + n.nodeSize, {}, { open: true }));
        return !n.isTextblock;
      });
      return DecorationSet.create(state.doc, out);
    },
    handleDOMEvents: {
      focus: (view) => (view.dispatch(view.state.tr.setMeta(writing, true)), false),
      // In the language of a block he's still at it.
      blur: (view, e) => (view.dom.contains(e.relatedTarget as globalThis.Node | null) || view.dispatch(view.state.tr.setMeta(writing, false)), false),
      focusout: (view, e) => (e.target === view.dom || view.dom.contains(e.relatedTarget as globalThis.Node | null) || !writing.getState(view.state) || view.dispatch(view.state.tr.setMeta(writing, false)), false),
    },
  },
});

/** Code, with its language over it. */
class Code implements NodeView {
  dom: HTMLElement = document.createElement('pre');
  contentDOM = document.createElement('code');
  protected language: BlockField;

  constructor(
    protected node: Node,
    protected view: EditorView,
    protected at: () => number | undefined,
  ) {
    this.language = new BlockField(CodeLanguage, 'language', node.attrs.info as string, view, at, (tr, pos, name) => {
      const was = tr.doc.nodeAt(pos)!.attrs.info as string;
      const info = withLanguage(was, name);
      // The dollars around math go, as another language can't have them.
      return info === was ? tr : tr.setNodeAttribute(pos, 'info', info).setNodeAttribute(pos, 'dollars', null);
    });
    this.contentDOM.spellcheck = false;
    this.dom.append(this.language.dom, this.contentDOM);
  }

  update(node: Node, _decorations: readonly Decoration[]): boolean {
    if (node.type !== this.node.type || drawOf(node) !== drawOf(this.node)) return false;
    this.node = node;
    this.language.show(node.attrs.info as string);
    return true;
  }

  stopEvent(e: Event): boolean {
    return this.language.has(e);
  }

  ignoreMutation(m: { target: globalThis.Node }): boolean {
    return !this.contentDOM.contains(m.target);
  }

  destroy(): void {
    this.language.destroy();
  }
}

/** A block that's drawn, with its source in its place while he's in it. */
class Block extends Code {
  private figure = document.createElement('div');
  private wrong = document.createElement('p');
  private shown: string | null = null;

  constructor(node: Node, view: EditorView, at: () => number | undefined, decorations: readonly Decoration[]) {
    super(node, view, at);
    const source = this.dom;
    this.dom = document.createElement('div');
    this.dom.className = 'drawn-block';
    this.figure.className = 'figure';
    this.wrong.className = 'error';
    for (const el of [this.figure, this.wrong]) el.contentEditable = 'false';
    this.figure.addEventListener('mousedown', (e) => {
      const pos = this.at();
      if (e.button || pos === undefined) return;
      e.preventDefault();
      const { state } = this.view;
      this.view.dispatch(state.tr.setSelection(TextSelection.create(state.doc, pos + 1 + this.node.content.size)));
      this.view.focus();
    });
    this.dom.append(source, this.figure, this.wrong);
    this.draw(decorations);
  }

  private draw(decorations: readonly Decoration[]): void {
    const open = decorations.some((d) => (d.spec as { open?: boolean }).open);
    this.dom.classList.toggle('open', open);
    const source = this.node.textContent;
    if (open || this.shown === source) return;
    this.shown = source;
    void drawOf(this.node)!(this.figure, source).then((wrong) => {
      if (this.shown !== source) return;
      // It may have been the connection.
      if (wrong) this.shown = null;
      this.dom.classList.toggle('wrong', !!wrong);
      this.wrong.textContent = wrong ?? '';
    });
  }

  override update(node: Node, decorations: readonly Decoration[]): boolean {
    if (!super.update(node, decorations)) return false;
    this.draw(decorations);
    return true;
  }
}

export const codeBlock: NodeViewConstructor = (node, view, at, decorations) => (drawOf(node) ? new Block(node, view, at, decorations) : new Code(node, view, at));

/** An arrow toward a drawn block goes into its source, which the browser can't see to go to. */
const into =
  (key: 'up' | 'down' | 'left' | 'right'): Command =>
  (state, dispatch, view) => {
    const { $from, empty } = state.selection;
    const by = key === 'up' || key === 'left' ? -1 : 1;
    if (!empty || !$from.parent.isTextblock || !view?.endOfTextblock(key, state)) return false;
    const next = Selection.findFrom(state.doc.resolve(by < 0 ? $from.before() : $from.after()), by);
    if (!next || !drawOf(next.$from.parent)) return false;
    dispatch?.(state.tr.setSelection(next).scrollIntoView());
    return true;
  };

/** From code to its language: in code, Tab only sets it in. */
const toLanguage: Command = (state, dispatch, view) => {
  const { $from } = state.selection;
  if ($from.parent.type !== nodes.code_block) return false;
  if (dispatch) (view?.nodeDOM($from.before()) as HTMLElement | null)?.querySelector<HTMLElement>('.language input')?.focus();
  return true;
};

export const drawnKeys: Record<string, Command> = { 'Shift-Tab': toLanguage, ArrowUp: into('up'), ArrowDown: into('down'), ArrowLeft: into('left'), ArrowRight: into('right') };
