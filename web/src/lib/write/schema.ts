// What a description can hold while it's written on the page: the same
// pieces lib/markdown.ts reads, drawn with the same tags.

import { Schema, type DOMOutputSpec, type Node } from 'prosemirror-model';
import { CALLOUTS, safeUrl, type Align, type Callout } from '../markdown';

const whole = (v: string | null, or: number) => (v && /^\d+$/.test(v) ? Number(v) : or);

export const schema = new Schema({
  nodes: {
    doc: { content: 'block+' },
    paragraph: { content: 'inline*', group: 'block', parseDOM: [{ tag: 'p' }], toDOM: () => ['p', 0] },
    /** [words]: https://… says where [words] go. It shows as it's written. */
    definition: { content: 'text*', marks: '', group: 'block', parseDOM: [{ tag: 'p.definition', priority: 60 }], toDOM: () => ['p', { class: 'definition' }, 0] },
    heading: {
      attrs: { level: { default: 1, validate: 'number' } },
      content: '(text | picture)*',
      group: 'block',
      defining: true,
      parseDOM: [1, 2, 3, 4, 5, 6].map((level) => ({ tag: `h${level}`, attrs: { level } })),
      toDOM: (n) => [`h${n.attrs.level as number}`, 0],
    },
    /** `mark` is how his text writes it: -, * or +. */
    bullet_list: {
      attrs: { mark: { default: '-', validate: 'string' } },
      content: 'list_item+',
      group: 'block',
      parseDOM: [{ tag: 'ul' }],
      toDOM: () => ['ul', 0],
    },
    /** `mark` is what follows the number: . or ). */
    ordered_list: {
      attrs: { start: { default: 1, validate: 'number' }, mark: { default: '.', validate: 'string' } },
      content: 'list_item+',
      group: 'block',
      parseDOM: [{ tag: 'ol', getAttrs: (el) => ({ start: whole(el.getAttribute('start'), 1) }) }],
      toDOM: (n) => (n.attrs.start === 1 ? ['ol', 0] : ['ol', { start: n.attrs.start as number }, 0]),
    },
    /** `done` is null for an item with no box. */
    list_item: {
      attrs: { done: { default: null, validate: 'boolean|null' } },
      content: 'block+',
      defining: true,
      parseDOM: [
        {
          tag: 'li',
          getAttrs: (el) => {
            const box = el.querySelector<HTMLInputElement>(':scope > input[type="checkbox"], :scope > p > input[type="checkbox"], :scope > label > input[type="checkbox"]');
            return { done: box ? box.checked : null };
          },
        },
      ],
      toDOM: (n): DOMOutputSpec =>
        n.attrs.done === null
          ? ['li', 0]
          : ['li', { class: 'task' }, ['input', { type: 'checkbox', contenteditable: 'false', ...(n.attrs.done ? { checked: '' } : {}) }], ['div', 0]],
    },
    /** `label` is what [^label] in the text says to find it. */
    footnote: {
      attrs: { label: { validate: 'string' } },
      content: 'block+',
      group: 'block',
      defining: true,
      parseDOM: [{ tag: 'div.footnote', getAttrs: (el) => (/^[^\]\s]+$/.test(el.dataset.n ?? '') ? { label: el.dataset.n! } : false) }],
      toDOM: (n) => ['div', { class: 'footnote', 'data-n': n.attrs.label as string }, 0],
    },
    /** `callout`: what kind of box it is, or null for a plain quote. */
    blockquote: {
      attrs: { callout: { default: null, validate: 'string|null' } },
      content: 'block+',
      group: 'block',
      defining: true,
      parseDOM: [
        { tag: 'blockquote.callout', getAttrs: (el) => ({ callout: Object.keys(CALLOUTS).find((k) => el.classList.contains(k)) ?? null }), contentElement: 'div', priority: 60 },
        { tag: 'blockquote' },
      ],
      toDOM: (n): DOMOutputSpec =>
        n.attrs.callout
          ? ['blockquote', { class: `callout ${n.attrs.callout as string}` }, ['p', { class: 'callout-title', contenteditable: 'false' }, CALLOUTS[n.attrs.callout as Callout]], ['div', 0]]
          : ['blockquote', 0],
    },
    /** `info` is what follows the backticks, like a language. `dollars`: math in $$, on one 'line' or on 'lines'. */
    code_block: {
      attrs: { info: { default: '', validate: 'string' }, dollars: { default: null, validate: 'string|null' } },
      content: 'text*',
      marks: '',
      group: 'block',
      code: true,
      defining: true,
      parseDOM: [
        {
          tag: 'pre',
          preserveWhitespace: 'full',
          getAttrs: ({ dataset: { info = '', dollars } }) => ({ info: info.split('\n')[0]!.trim(), dollars: info === 'math' && (dollars === 'line' || dollars === 'lines') ? dollars : null }),
        },
      ],
      // Copied, it keeps its language.
      toDOM: ({ attrs: { info, dollars } }) => ['pre', { ...(info && { 'data-info': info as string }), ...(dollars && { 'data-dollars': dollars as string }) }, ['code', { spellcheck: 'false' }, 0]],
    },
    horizontal_rule: { group: 'block', parseDOM: [{ tag: 'hr' }], toDOM: () => ['hr'] },
    table: {
      content: 'table_row+',
      group: 'block',
      isolating: true,
      parseDOM: [{ tag: 'table' }],
      toDOM: () => ['table', ['tbody', 0]],
    },
    table_row: { content: 'table_cell+', parseDOM: [{ tag: 'tr' }], toDOM: () => ['tr', 0] },
    /** The first row's cells are the heads. A column's align is on each of its cells. */
    table_cell: {
      attrs: { head: { default: false, validate: 'boolean' }, align: { default: null, validate: 'string|null' } },
      content: '(text | picture)*',
      isolating: true,
      parseDOM: ['td', 'th'].map((tag) => ({
        tag,
        getAttrs: (el: HTMLElement) => {
          const align = el.getAttribute('align') || el.style.textAlign;
          return { head: tag === 'th', align: ['left', 'center', 'right'].includes(align) ? align : null };
        },
      })),
      toDOM: (n) => [n.attrs.head ? 'th' : 'td', n.attrs.align ? { align: n.attrs.align as string } : {}, 0],
    },
    text: { group: 'inline' },
    picture: {
      attrs: { file: { validate: 'string' }, alt: { default: '', validate: 'string' } },
      inline: true,
      group: 'inline',
      draggable: true,
      parseDOM: [
        {
          tag: 'img[data-file]',
          getAttrs: (el) => (/^[\w-]{1,64}$/.test(el.dataset.file!) ? { file: el.dataset.file!, alt: el.dataset.alt ?? el.getAttribute('alt') ?? '' } : false),
        },
      ],
      toDOM: (n) => ['img', { 'data-file': n.attrs.file as string, 'data-alt': n.attrs.alt as string, alt: n.attrs.alt as string }],
    },
    hard_break: { inline: true, group: 'inline', selectable: false, linebreakReplacement: true, parseDOM: [{ tag: 'br' }], toDOM: () => ['br'] },
  },
  // In the order they wrap each other.
  marks: {
    /** A letter typed with a \ before it: only itself, never a mark. It lasts while the page is open. */
    literal: { inclusive: false, excludes: '', toDOM: () => ['span', 0] },
    link: {
      /** `title` shows on hover. `picture`: it's written as one, but on a site and not kept in slate. */
      attrs: { href: { validate: 'string' }, title: { default: '', validate: 'string' }, picture: { default: false, validate: 'boolean' } },
      inclusive: false,
      parseDOM: [{ tag: 'a[href]', getAttrs: (el) => (safeUrl(el.getAttribute('href')!) ? { href: safeUrl(el.getAttribute('href')!), title: el.title } : false) }],
      toDOM: (m) => ['a', { href: m.attrs.href as string, ...(m.attrs.title && { title: m.attrs.title as string }), target: '_blank', rel: 'noopener noreferrer' }, 0],
    },
    strong: {
      parseDOM: [
        { tag: 'strong' },
        // Google Docs wraps what it copies in a <b> that isn't bold.
        { tag: 'b', getAttrs: (el) => el.style.fontWeight !== 'normal' && null },
        { style: 'font-weight', getAttrs: (v) => /^(bold(er)?|[6-9]\d\d)$/.test(v) && null },
      ],
      toDOM: () => ['strong', 0],
    },
    em: { parseDOM: [{ tag: 'i' }, { tag: 'em' }, { style: 'font-style=italic' }], toDOM: () => ['em', 0] },
    strike: { parseDOM: [{ tag: 's' }, { tag: 'del' }, { style: 'text-decoration=line-through' }], toDOM: () => ['del', 0] },
    /** $x^2$, dollars and all: math.ts keeps it on what is math, and drawn.ts draws it. */
    math: { code: true, inclusive: false, parseDOM: [{ tag: 'span.math' }], toDOM: () => ['span', { class: 'math', spellcheck: 'false' }, 0] },
    /** [^1], brackets and all, the same way. */
    note: { code: true, inclusive: false, parseDOM: [{ tag: 'span.note' }], toDOM: () => ['span', { class: 'note' }, 0] },
    code: { code: true, parseDOM: [{ tag: 'code' }], toDOM: () => ['code', { spellcheck: 'false' }, 0] },
  },
});

export const { nodes, marks } = schema;

/** Whether a text is math or [^1]: the page shows what it says, and it's written as it is. */
export const isSource = (n: Node): boolean => n.marks.some((m) => m.type === marks.math || m.type === marks.note);

export const alignOf = (cell: Node): Align => cell.attrs.align as Align;
