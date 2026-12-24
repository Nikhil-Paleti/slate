// The parts of the page that do more than show: boxes that tick, and
// pictures, which only have a name in the text and are looked up here.

import type { Node } from 'prosemirror-model';
import type { EditorView, NodeView, NodeViewConstructor } from 'prosemirror-view';
import CalloutKind from '../../components/CalloutKind.svelte';
import type { Pictures } from '../pictures.svelte';
import { fillIn } from '../show-pictures.svelte';
import { codeBlock } from './drawn';
import { BlockField } from './field.svelte';

/** A list item, with a box to tick where it has one. */
class Item implements NodeView {
  dom = document.createElement('li');
  contentDOM: HTMLElement = this.dom;
  private box: HTMLInputElement | null = null;

  constructor(
    private node: Node,
    view: EditorView,
    at: () => number | undefined,
  ) {
    if (node.attrs.done === null) return;
    this.dom.className = 'task';
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.contentEditable = 'false';
    box.addEventListener('change', () => {
      const pos = at();
      if (pos !== undefined) view.dispatch(view.state.tr.setNodeAttribute(pos, 'done', box.checked));
    });
    this.box = box;
    this.contentDOM = document.createElement('div');
    this.dom.append(box, this.contentDOM);
    this.draw();
  }

  private draw(): void {
    if (!this.box) return;
    this.box.checked = this.node.attrs.done as boolean;
    this.box.setAttribute('aria-label', this.node.firstChild!.textContent);
  }

  update(node: Node): boolean {
    if (node.type !== this.node.type || (node.attrs.done === null) !== (this.node.attrs.done === null)) return false;
    this.node = node;
    this.draw();
    return true;
  }

  stopEvent(e: Event): boolean {
    return e.target === this.box;
  }

  ignoreMutation(m: { target: globalThis.Node }): boolean {
    return m.target === this.box || (!!this.box && m.target === this.dom);
  }
}

/** A quote, or a callout with its kind to pick as its title. */
class Quote implements NodeView {
  dom = document.createElement('blockquote');
  contentDOM: HTMLElement = this.dom;
  private kind: BlockField | null = null;

  constructor(
    private node: Node,
    view: EditorView,
    at: () => number | undefined,
  ) {
    if (!node.attrs.callout) return;
    this.kind = new BlockField(CalloutKind, 'callout-title', node.attrs.callout as string, view, at, (tr, pos, kind) => (tr.doc.nodeAt(pos)!.attrs.callout === kind ? tr : tr.setNodeAttribute(pos, 'callout', kind)));
    this.contentDOM = document.createElement('div');
    this.dom.append(this.kind.dom, this.contentDOM);
    this.draw();
  }

  private draw(): void {
    if (this.kind) this.dom.className = `callout ${this.node.attrs.callout as string}`;
  }

  update(node: Node): boolean {
    if (node.type !== this.node.type || !node.attrs.callout !== !this.kind) return false;
    this.node = node;
    this.kind?.show(node.attrs.callout as string);
    this.draw();
    return true;
  }

  stopEvent(e: Event): boolean {
    return !!this.kind?.has(e);
  }

  ignoreMutation(m: { target: globalThis.Node }): boolean {
    return !!this.kind && (m.target === this.dom || this.kind.dom.contains(m.target));
  }

  destroy(): void {
    this.kind?.destroy();
  }
}

/** A picture, or its words with why it isn't here yet. */
class Picture implements NodeView {
  dom = document.createElement('img');
  private stop: () => void = () => {};

  constructor(node: Node, pictures: Pictures | undefined) {
    const file = node.attrs.file as string;
    const alt = node.attrs.alt as string;
    this.dom.dataset.file = file;
    this.dom.dataset.alt = alt;
    this.dom.alt = alt;
    if (!pictures) return;
    this.stop = $effect.root(() => fillIn(pictures, this.dom, file, alt));
  }

  ignoreMutation(): boolean {
    return true;
  }

  destroy(): void {
    this.stop();
  }
}

export const pieces = (pictures: Pictures | undefined): Record<string, NodeViewConstructor> => ({
  blockquote: (node, view, at) => new Quote(node, view, at),
  code_block: codeBlock,
  list_item: (node, view, at) => new Item(node, view, at),
  picture: (node) => new Picture(node, pictures),
});
