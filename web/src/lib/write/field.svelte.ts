// A field on a block for what it is, like the language of code. It sits in
// the block but isn't part of its text.

import type { Node } from 'prosemirror-model';
import { closeHistory } from 'prosemirror-history';
import { Selection, type Transaction } from 'prosemirror-state';
import type { EditorView } from 'prosemirror-view';
import { mount, unmount, type Component } from 'svelte';

export interface FieldProps {
  value: string;
  onpick: (value: string) => void;
  onclose: () => void;
}

export class BlockField {
  dom = document.createElement('div');
  private props = $state({ value: '', onpick: (value: string) => this.pick(value), onclose: () => this.leave() });
  private field: Record<string, unknown>;

  constructor(
    What: Component<FieldProps>,
    className: string,
    value: string,
    private view: EditorView,
    private at: () => number | undefined,
    /** Makes the block at a place in the page what he picked. */
    private change: (tr: Transaction, at: number, value: string) => Transaction,
  ) {
    this.dom.className = className;
    this.dom.contentEditable = 'false';
    this.dom.addEventListener('keydown', (e) => {
      if (e.key !== 'Tab' || e.shiftKey) return;
      e.preventDefault();
      this.toText();
    });
    this.show(value);
    this.field = mount(What, { target: this.dom, props: this.props });
  }

  show(value: string): void {
    this.props.value = value;
  }

  has(e: Event): boolean {
    return this.dom.contains(e.target as globalThis.Node);
  }

  private pick(value: string): void {
    const pos = this.at();
    if (pos === undefined) return;
    // It's one step to undo.
    const tr = this.change(closeHistory(this.view.state.tr), pos, value);
    if (tr.docChanged) this.view.dispatch(tr);
    this.toText(pos);
  }

  /** Closed with Escape, he goes on in the text. If he pressed somewhere else, he's there. */
  private leave(): void {
    if (this.dom.contains(document.activeElement)) this.toText();
  }

  private toText(pos = this.at()): void {
    if (pos === undefined) return;
    const { state } = this.view;
    const end = pos + (state.doc.nodeAt(pos) as Node).nodeSize;
    const { from, to } = state.selection;
    if (from <= pos || to >= end) this.view.dispatch(state.tr.setSelection(Selection.near(state.doc.resolve(end - 1), -1)));
    this.view.focus();
  }

  destroy(): void {
    void unmount(this.field);
  }
}
