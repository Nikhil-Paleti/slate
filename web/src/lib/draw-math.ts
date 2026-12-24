// Draws math. KaTeX, its styles and its letters are loaded the first time
// there's math to draw, and the service worker keeps them from then on.
// It draws with elements and styles set by script, so slate's security
// header doesn't have to let anything more in.

import type { Attachment } from 'svelte/attachments';

type Katex = typeof import('katex').default;

let katex: Katex | undefined;
let loading: Promise<Katex> | undefined;

function load(): Promise<Katex> {
  loading ??= Promise.all([import('katex'), import('katex/dist/katex.min.css')]).then(
    ([m]) => (katex = m.default),
    (e: unknown) => {
      // Offline and never here before: the next one tries again.
      loading = undefined;
      throw e;
    },
  );
  return loading;
}

/** Draws into `el` and says what's wrong with the math, or null. Its source shows until it can be drawn. */
export async function drawMath(el: HTMLElement, tex: string, large: boolean): Promise<string | null> {
  const draw = (k: Katex): string | null => {
    try {
      k.render(tex, el, { displayMode: large, throwOnError: true, strict: false });
      // KaTeX writes the width of some shapes, like the arrow of \vec, as text, which the header stops.
      for (const svg of el.querySelectorAll<SVGElement>('svg[style]')) svg.style.cssText = svg.getAttribute('style')!;
      return null;
    } catch (e) {
      el.textContent = tex;
      return e instanceof Error ? e.message.replace(/^KaTeX parse error: /, '') : String(e);
    }
  };
  if (katex) return draw(katex);
  el.textContent = tex;
  try {
    return draw(await load());
  } catch {
    return null;
  }
}

/** Draws the math in the `html` just put in this element. */
export function showMath(html: string): Attachment {
  return (node) => {
    if (!html.includes('data-math=')) return;
    for (const el of node.querySelectorAll<HTMLElement>('[data-math]')) void drawMath(el, el.dataset.tex!, el.dataset.math === 'large');
  };
}
