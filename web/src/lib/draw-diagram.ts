// Draws Mermaid diagrams. Mermaid is loaded the first time there's one to
// draw, and each kind of diagram with the first of its kind. The service
// worker keeps them from then on.
//
// Anybody who writes a card writes its diagrams, agents too. So one is shown
// as a picture: nothing in it can run, be clicked or load anything, whatever
// its text says. It's drawn in plain colors, as a picture can't see the page's.

import type { Attachment } from 'svelte/attachments';

type Mermaid = typeof import('mermaid').default;

let loading: Promise<Mermaid> | undefined;

function load(): Promise<Mermaid> {
  loading ??= import('mermaid').then(
    (m) => m.default,
    (e: unknown) => {
      // Offline and never here before: the next one tries again.
      loading = undefined;
      throw e;
    },
  );
  return loading;
}

/** Mermaid's names for the colors, and slate's. */
const COLORS = {
  background: 'surface',
  textColor: 'on-surface',
  lineColor: 'on-surface-variant',
  primaryColor: 'primary-container',
  primaryTextColor: 'on-primary-container',
  primaryBorderColor: 'primary',
  secondaryColor: 'secondary-container',
  secondaryTextColor: 'on-secondary-container',
  tertiaryColor: 'surface-container',
  tertiaryTextColor: 'on-surface',
};

/** The colors where `el` is, as they are right now. */
function colorsAt(el: HTMLElement): Record<string, string> {
  const probe = document.createElement('i');
  el.append(probe);
  const out: Record<string, string> = {};
  for (const [name, color] of Object.entries(COLORS)) {
    probe.style.color = `var(--mica-${color})`;
    const is = getComputedStyle(probe).color;
    if (is.startsWith('rgb')) out[name] = is;
  }
  probe.remove();
  return out;
}

const isDark = (color = ''): boolean => (color.match(/\d+/g) ?? []).slice(0, 3).reduce((sum, x) => sum + Number(x), 0) < 384 && color !== '';

/** What each place shows, to draw it again when the colors change. */
const shown = new WeakMap<Element, string>();
let watching = false;

function watchColors(): void {
  if (watching) return;
  watching = true;
  const again = () => {
    for (const el of document.querySelectorAll<HTMLElement>('.diagram')) if (shown.has(el)) void drawDiagram(el, shown.get(el)!);
  };
  matchMedia('(prefers-color-scheme: dark)').addEventListener('change', again);
  new MutationObserver(again).observe(document.documentElement, { attributeFilter: ['data-mica-accent', 'data-theme'] });
}

/** Draws into `el` and says what's wrong with the diagram, or null. Its source shows until it can be drawn. */
export async function drawDiagram(el: HTMLElement, source: string): Promise<string | null> {
  if (!el.querySelector('img')) el.textContent = source;
  el.classList.add('diagram');
  shown.set(el, source);
  watchColors();
  try {
    const mermaid = await load();
    if (shown.get(el) !== source) return null;
    const colors = colorsAt(el);
    const { svg, width, height } = await mermaid.render('d', source, {
      config: { securityLevel: 'strict', theme: 'base', themeVariables: { ...colors, darkMode: isDark(colors.background) }, output: { cssVariables: false } },
    });
    if (shown.get(el) !== source) return null;
    const img = document.createElement('img');
    const says = new DOMParser().parseFromString(svg, 'image/svg+xml').querySelectorAll('title, desc, text');
    img.alt = `Diagram: ${[...says].map((x) => x.textContent.trim()).join(', ')}`;
    img.width = Math.ceil(width);
    img.height = Math.ceil(height);
    img.src = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
    img.onload = img.onerror = () => URL.revokeObjectURL(img.src);
    el.replaceChildren(img);
    return null;
  } catch (e) {
    if (shown.get(el) !== source) return null;
    el.textContent = source;
    const { code, message } = e as { code?: string; message: string };
    if (code === 'UNSUPPORTED_DIAGRAM') return 'Mermaid doesn’t know this kind of diagram.';
    if (/dynamically imported|module script|Importing a module/i.test(message)) return 'This kind of diagram needs a connection the first time it’s drawn.';
    return message.split('\n')[0]!;
  }
}

/** Draws the diagrams in the `html` just put in this element. */
export function showDiagrams(html: string): Attachment {
  return (node) => {
    if (!html.includes('class="diagram"')) return;
    for (const el of node.querySelectorAll<HTMLElement>('.diagram')) void drawDiagram(el, el.textContent).then((wrong) => (el.title = wrong ?? ''));
  };
}
