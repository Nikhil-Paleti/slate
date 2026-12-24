// Colors code by its language, in mica's colors (styles/markdown.css). What
// does it is loaded the first time there's code to color, and the service
// worker keeps it from then on.

import type { Attachment } from 'svelte/attachments';
import { languageOf } from './languages';

type Highlight = typeof import('./highlighter').highlight;

let highlight: Highlight | undefined;
let loading: Promise<void> | undefined;

/** Gets what colors code. Offline and never here before, it fails, and the next one tries again. */
export function loadColors(): Promise<void> {
  loading ??= import('./highlighter').then(
    (m) => void (highlight = m.highlight),
    (e: unknown) => {
      loading = undefined;
      throw e;
    },
  );
  return loading;
}

/** What gets a color, and highlight.js's names for what's in it. */
const KINDS = {
  keyword: 'keyword name section selector-tag',
  type: 'type built_in meta selector-class selector-id selector-pseudo selector-attr',
  name: 'title attr attribute property variable template-variable',
  string: 'string regexp char link addition',
  number: 'number literal symbol',
  comment: 'comment quote',
  removed: 'deletion',
};
const kinds = new Map(Object.entries(KINDS).flatMap(([kind, names]) => names.split(' ').map((n) => [n, kind] as const)));

/** The kind of a part, given the one it's in: `this` is a variable of the language, and code in a string is code again. */
function kindOf(className: string, around: string): string {
  const name = className.replace('hljs-', '');
  if (name === 'variable language_') return 'keyword';
  if (name === 'subst' || name.startsWith('language-')) return '';
  return kinds.get(name.split(' ')[0]!) ?? around;
}

export interface Colored {
  from: number;
  to: number;
  /** One of KINDS. */
  kind: string;
}

/** The parts of code that have a color. Null when what colors it isn't here yet. */
export function colorsOf(info: string, code: string): Colored[] | null {
  const language = languageOf(info);
  if (!language || language === 'math' || language === 'mermaid') return [];
  if (!highlight) return null;
  const out: Colored[] = [];
  const around = [''];
  let at = 0;
  for (const [text, opens] of (highlight(code, language) ?? '').matchAll(/<span class="([^"]*)">|<\/span>|&[^;]*;|[^<&]+/g)) {
    if (opens !== undefined) around.push(kindOf(opens, around.at(-1)!));
    else if (text === '</span>') around.pop();
    else {
      const from = at;
      at += text[0] === '&' ? 1 : text.length;
      const kind = around.at(-1)!;
      const last = out.at(-1);
      if (last?.to === from && last.kind === kind) last.to = at;
      else if (kind) out.push({ from, to: at, kind });
    }
  }
  return out;
}

/** Colors the code in the `html` just put in this element. */
export function showColors(html: string): Attachment {
  return (node) => {
    if (!html.includes('<code class="language-')) return;
    void loadColors().then(
      () => {
        for (const el of node.querySelectorAll<HTMLElement>('code[class^="language-"]')) colorIn(el);
      },
      () => {},
    );
  };
}

function colorIn(el: HTMLElement): void {
  const code = el.textContent;
  const parts: (Node | string)[] = [];
  let at = 0;
  for (const { from, to, kind } of colorsOf(el.className.slice('language-'.length), code)!) {
    const span = document.createElement('span');
    span.className = `code-${kind}`;
    span.textContent = code.slice(from, to);
    parts.push(code.slice(at, from), span);
    at = to;
  }
  el.replaceChildren(...parts, code.slice(at));
}
