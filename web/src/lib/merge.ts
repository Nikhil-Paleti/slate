// Puts two edits of one text together: what he typed and what came from an
// agent or another device, or what he changed and how the text was written.

/** `from` to `to` of the old list became `lines`. */
export interface Hunk {
  from: number;
  to: number;
  lines: string[];
}

/** Past this many pairs to compare, what's between the first and last change counts as one change. */
const MOST = 4_000_000;

/** What changed between two lists, in order, and as little of it as can be. */
export function diff(a: readonly string[], b: readonly string[]): Hunk[] {
  let start = 0;
  let endA = a.length;
  let endB = b.length;
  while (start < endA && start < endB && a[start] === b[start]) start++;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) endA--, endB--;
  const n = endA - start;
  const m = endB - start;
  if (!n && !m) return [];
  if (!n || !m || n * m > MOST) return [{ from: start, to: endA, lines: b.slice(start, endB) }];
  // The longest list of lines both keep, counted from the end.
  const w = m + 1;
  const best = new Uint32Array((n + 1) * w);
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--)
      best[i * w + j] = a[start + i] === b[start + j] ? best[(i + 1) * w + j + 1]! + 1 : Math.max(best[(i + 1) * w + j]!, best[i * w + j + 1]!);
  const out: Hunk[] = [];
  let i = 0;
  let j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && a[start + i] === b[start + j]) {
      i++, j++;
      continue;
    }
    const [i0, j0] = [i, j];
    while ((i < n || j < m) && !(i < n && j < m && a[start + i] === b[start + j]))
      if (j >= m || (i < n && best[(i + 1) * w + j]! >= best[i * w + j + 1]!)) i++;
      else j++;
    out.push({ from: start + i0, to: start + i, lines: b.slice(start + j0, start + j) });
  }
  return out;
}

/**
 * The same for lines: where as many came as went, each counts on its own.
 * Lines with the same `gist` are the same line, written differently. Then
 * empty ones only count beside those, not as something both have.
 */
export function lineDiff(a: readonly string[], b: readonly string[], gist?: (l: string) => string): Hunk[] {
  const keys = (list: readonly string[], side: string) => (gist ? list.map((l, i) => (l.trim() ? gist(l) : side + i)) : list);
  const out: Hunk[] = [];
  let i = 0;
  let j = 0;
  const line = () => {
    if (a[i] !== b[j]) out.push({ from: i, to: i + 1, lines: [b[j]!] });
    i++, j++;
  };
  for (const h of diff(keys(a, '\nA'), keys(b, '\nB'))) {
    while (i < h.from) line();
    if (h.to - h.from === h.lines.length) for (const _ of h.lines) line();
    else {
      out.push({ from: h.from, to: h.to, lines: b.slice(j, j + h.lines.length) });
      i = h.to;
      j += h.lines.length;
    }
  }
  while (i < a.length) line();
  return out;
}

/** The list with these changes made. */
export function apply(a: readonly string[], hunks: readonly Hunk[]): string[] {
  const out: string[] = [];
  let at = 0;
  for (const h of hunks) {
    for (; at < h.from; at++) out.push(a[at]!);
    out.push(...h.lines);
    at = h.to;
  }
  for (; at < a.length; at++) out.push(a[at]!);
  return out;
}

/** Both sets of changes to `base`; where they touch, `clash` says what stands. */
function join(base: readonly string[], mine: Hunk[], theirs: Hunk[], clash: (base: string[], mine: string[], theirs: string[]) => string[]): string[] {
  const out: Hunk[] = [];
  let i = 0;
  let j = 0;
  while (i < mine.length || j < theirs.length) {
    const [m0, t0] = [mine[i], theirs[j]];
    // What goes in at a place comes before what changes there.
    const isMine = !t0 || (!!m0 && (m0.from < t0.from || (m0.from === t0.from && m0.to === m0.from)));
    const { from } = isMine ? m0! : t0;
    let to = from;
    const [i0, j0] = [i, j];
    const take = (h: Hunk) => void (to = Math.max(to, h.to));
    take(isMine ? mine[i++]! : theirs[j++]!);
    // Everything that overlaps, or goes in at the same place, is settled together.
    const joins = (h: Hunk | undefined) => !!h && (h.from < to || (h.from === from && h.to === to));
    while (joins(mine[i]) || joins(theirs[j])) take(joins(mine[i]) ? mine[i++]! : theirs[j++]!);
    const was = base.slice(from, to);
    const side = (hs: Hunk[]) => apply(was, hs.map((h) => ({ ...h, from: h.from - from, to: h.to - from })));
    const [m, t] = [mine.slice(i0, i), theirs.slice(j0, j)];
    const lines = !t.length ? side(m) : !m.length ? side(t) : clash(was, side(m), side(t));
    out.push({ from, to, lines });
  }
  return apply(base, out);
}

const words = (lines: string[]): string[] => lines.join('\n').match(/\s|[^\s\w]|\w+/g) ?? [];
const same = (a: string[], b: string[]): boolean => a.length === b.length && a.every((x, i) => x === b[i]);

/** What went in at one place from both, or the one that holds the other. */
function together(first: string[], then: string[], between: string[] = []): string[] {
  const [a, b] = [first.join('\n').trim(), then.join('\n').trim()];
  return a.includes(b) ? first : b.includes(a) ? then : [...first, ...between, ...then];
}

export interface Keep {
  /** Whose words stand where both changed the same ones. */
  keep?: 'mine' | 'theirs';
  /** Keeps what's new from both where it went in at the same place, theirs first. */
  both?: boolean;
}

/** Both sets of changes to these lines. Where they changed the same lines, both changes to the words in them. */
export function weave(base: readonly string[], mine: Hunk[], theirs: Hunk[], { keep = 'mine', both = false }: Keep = {}): string[] {
  return join(base, mine, theirs, (was, m, t) => {
    if (same(m, t)) return m;
    if (both && !was.some((l) => l.trim())) return together(t, m, was.length ? [''] : []);
    if (!was.length) return keep === 'mine' ? m : t;
    const w = words(was);
    const pick = (old: string[], a: string[], c: string[]) => (both && !old.length ? together(c, a) : keep === 'mine' ? a : c);
    return join(w, diff(w, words(m)), diff(w, words(t)), pick).join('').split('\n');
  });
}

/** `base` with both edits, line by line and then word by word. */
export function merge(base: string, mine: string, theirs: string, how?: Keep): string {
  const b = base.split('\n');
  return weave(b, lineDiff(b, mine.split('\n')), lineDiff(b, theirs.split('\n')), how).join('\n');
}
