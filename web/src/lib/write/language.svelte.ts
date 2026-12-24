// The field for a block of code's language, which sits in the block but isn't
// part of its text.

import type { Node } from 'prosemirror-model';
import { closeHistory } from 'prosemirror-history';
import { TextSelection } from 'prosemirror-state';
import type { EditorView } from 'prosemirror-view';
import { mount, unmount } from 'svelte';
import CodeLanguage from '../../components/CodeLanguage.svelte';
import { withLanguage } from '../languages';

export class Language {
  dom = document.createElement('div');
  private props = $state({ info: '', onpick: (name: string) => this.pick(name), onclose: () => this.leave() });
  private field: Record<string, unknown>;

  constructor(
    node: Node,
    private view: EditorView,
    private at: () => number | undefined,
  ) {
    this.dom.className = 'language';
    this.dom.contentEditable = 'false';
    this.dom.addEventListener('keydown', (e) => {
      if (e.key !== 'Tab' || e.shiftKey) return;
      e.preventDefault();
      this.toCode();
    });
    this.show(node);
    this.field = mount(CodeLanguage, { target: this.dom, props: this.props });
  }

  show(node: Node): void {
    this.props.info = node.attrs.info as string;
  }

  private pick(name: string): void {
    const pos = this.at();
    if (pos === undefined) return;
    const info = withLanguage(this.props.info, name);
    // It's one step to undo. The dollars around math go, as another language can't have them.
    if (info !== this.props.info) this.view.dispatch(closeHistory(this.view.state.tr).setNodeAttribute(pos, 'info', info).setNodeAttribute(pos, 'dollars', null));
    this.toCode(pos);
  }

  /** Closed with Escape, he goes on in the code. If he pressed somewhere else, he's there. */
  private leave(): void {
    if (this.dom.contains(document.activeElement)) this.toCode();
  }

  private toCode(pos = this.at()): void {
    if (pos === undefined) return;
    const { state } = this.view;
    const end = pos + state.doc.nodeAt(pos)!.nodeSize;
    const { from, to } = state.selection;
    if (from <= pos || to >= end) this.view.dispatch(state.tr.setSelection(TextSelection.create(state.doc, end - 1)));
    this.view.focus();
  }

  destroy(): void {
    void unmount(this.field);
  }
}
