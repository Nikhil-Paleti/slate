// Markdown for descriptions and notes, read into a tree that the page
// editor and this file's HTML both use, so a text looks the same wherever
// it shows. The HTML escapes everything and only ever adds its own tags, so
// whatever a task says (or an agent wrote into it) can't run script or load
// anything. Links must be http, https or mailto, and open in a new tab
// without a referrer. One to github.com/… goes to https://github.com/….
//
// Covers what GitHub does (gfm.test.ts goes through its standard): headings,
// - and 1. lists with anything in them, - [ ] task lists, > quotes,
// ``` and set-in code blocks, `code`, **bold**, *italic*, ~~strike~~, [links](https://…),
// bare https:// and github.com/… links, --- rules, | tables | and ![pictures](slate-file:<id>)
// kept in slate, and \ before a mark that's only itself. A picture has no
// address here, only its id, for what draws it to look up; one on another
// site is shown as a link.

/** Where something is in the text it was read from, and how many letters open and close it. */
export interface Place {
  from: number;
  to: number;
  opens: number;
  closes: number;
}

export type Inline =
  | { kind: 'text'; text: string }
  | { kind: 'code'; text: string; at: Place }
  | { kind: 'strong' | 'em' | 'strike'; inside: Inline[]; at: Place }
  /** `bare`: an address on its own in the text. `picture`: written as one, but it isn't kept in slate. */
  | { kind: 'link'; href: string; title?: string; inside: Inline[]; bare?: boolean; picture?: boolean; at?: Place }
  | { kind: 'break' }
  /** $x^2$ or $$x^2$$: `text` is all of it, `tex` what's between. */
  | { kind: 'math'; text: string; tex: string; large: boolean; at: Place }
  /** [^1], for a footnote the text has. */
  | { kind: 'note'; text: string; label: string; at: Place }
  | { kind: 'picture'; file: string; alt: string; at: Place };

export interface ListItem {
  /** Whether its box is ticked, or null where it has none. */
  done: boolean | null;
  inside: Block[];
}

export const CALLOUTS = { note: 'Note', tip: 'Tip', important: 'Important', warning: 'Warning', caution: 'Caution' } as const;
export type Callout = keyof typeof CALLOUTS;

export type Align = 'left' | 'center' | 'right' | null;

export type Block =
  | { kind: 'heading'; level: number; text: Inline[] }
  | { kind: 'paragraph'; text: Inline[] }
  /** [words]: https://… says where [words] go. `text` is all of it. */
  | { kind: 'definition'; text: string }
  | { kind: 'list'; ordered: boolean; start: number; mark: string; items: ListItem[] }
  /** [^1]: words, with more of them set in by four. */
  | { kind: 'footnote'; label: string; inside: Block[] }
  /** `callout`: a box that says what kind of thing it is, as > [!NOTE] does. */
  | { kind: 'quote'; inside: Block[]; callout?: Callout }
  /** `dollars`: math between $$ and $$, on one line or on lines of their own. ```math says the same. */
  | { kind: 'code'; info: string; text: string; dollars?: 'line' | 'lines' }
  | { kind: 'rule' }
  | { kind: 'table'; align: Align[]; rows: Inline[][][] };

const ESC: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' };

export function escapeHtml(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ESC[c]!);
}

/** The address if a text may link to it. */
export function safeUrl(url: string): string | null {
  const u = url.trim();
  return /^(https?:\/\/|mailto:)[^\s<>"']+$/i.test(u) ? u : null;
}

/** What a site's name ends in where it stands on its own, as in "see notes.com". */
const SITES = 'com|org|net|edu|gov|io|dev|ai|app|co|uk|eu';
/** These end a file or a word as often, so they need a page after them: docs.rs/serde is a link and main.rs isn't. */
const SITES_WITH_PAGE = `${SITES}|rs|sh|me|gg|fm|tv|us|ca|de|fr|it|es|nl|ch|se|no|pl|be|at|in|jp|au|nz|xyz|so|to|cc|ly|gl|gle|info|blog|page|pub|wiki|news|tech|cloud|site|online|store|shop|design|tools|studio|team|work|space|world|live|video|chat|social|systems|network|computer|science|academy|school|edu|mil|int`;
const HOST = '(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\\.)+';
/** An address without its https://, where it can only be one. */
const SITE = new RegExp(`(?:www\\.${HOST}[a-z]{2,}|${HOST}(?:${SITES})|${HOST}(?:${SITES_WITH_PAGE})(?=[:\\d]*/[^\\s/]))(?![\\w@-]|\\.\\w)(?::\\d+)?(?:[/?#][^\\s<\`]*)?`, 'iy');
/** The same where [words](…) already say it's a link: any name with a dot that isn't a file's. */
const NAMED_SITE = new RegExp(`^${HOST}(?!(?:md|rs|py|js|ts|jsx|tsx|json|txt|html?|css|sh|toml|ya?ml|csv|pdf|png|jpe?g|gif|svg|webp|zip|mov|mp4|cc|cpp|java|sql|log|lock|svelte)$)[a-z]{2,}(?::\\d+)?(?:[/?#][^\\s<>"']*)?$`, 'i');

/** An address with what can't be in one written the way browsers do. */
const encoded = (url: string): string => url.replace(/[\s"'<>]/g, (c) => (c === "'" ? '%27' : encodeURIComponent(c)));

/** Where [words](to) lead, or null where they can't. */
export function linkTo(to: string): string | null {
  to = encoded(to.trim());
  return safeUrl(to) ?? (NAMED_SITE.test(to) ? `https://${to}` : null);
}

/** Where a text leads if all of it is an address. */
export function bareLink(text: string): string | null {
  const [first, more] = readInline(text);
  return first?.kind === 'link' && first.bare && !more ? first.href : null;
}

/** The text that shows a file kept in slate. */
export function pictureText(id: string, alt: string): string {
  return `![${alt.replace(/[[\]\n]/g, ' ').trim()}](slate-file:${id})`;
}

/** The ids of the files a text shows, each once. */
export function filesIn(text: string): string[] {
  return [...new Set([...text.matchAll(/\(slate-file:([\w-]{1,64})\)/g)].map((m) => m[1]!))];
}

export const PUNCTUATION = /[!-/:-@[-`{-~]/;
const TICKS = /`+/y;
const ADDRESS = /https?:\/\/[^\s<`]+/iy;
const MAIL = /[\w.+-]+@[a-z0-9_-]+(?:\.[a-z0-9_-]+)*\.[a-z0-9_-]*[a-z0-9](?![\w@-])/iy;
/** <https://…> and <someone@…>. */
const ANGLED = /<(?:([a-z][a-z0-9+.-]{1,31}:[^\s<>]*)|([\w.!#$%&'*+/=?^`{|}~-]+@[a-z0-9-]+(?:\.[a-z0-9-]+)*))>/iy;
/** Math the way GitHub takes it: right against its $, on one line. $`…`$ is for math full of marks. */
const MATH = /\$\$(?!\$)((?:\\.|[^$\\\n])+)\$\$|\$`([^`\n]+)`\$(?!\w)|\$(?![\s$`])((?:\\.|[^$\\\n])+)(?<!\s)\$(?![\w$])/y;
/** "$5 and $", "$20-30 a month": an amount, with words after it. */
const PRICE = /^\d[\d.,]*\s?[kmb]?\b(?:[^\\{}^_=]*[a-z]{3}|\s(?:to|or)\s)/i;
/** An HTML tag or comment. It's only text, with nothing in it read as marks. */
const HTML = /<(?:\/?[a-z][a-z0-9-]*(?:\s+[a-z_:][\w.:-]*(?:\s*=\s*(?:[^\s"'=<>`]+|'[^']*'|"[^"]*"))?)*\s*\/?|!--(?!-?>)[\s\S]*?--)>/iy;
const ENTITY = /&(?:#(\d{1,7})|#x([\da-f]{1,6})|([a-z][a-z\d]*));/iy;

function at(re: RegExp, s: string, i: number): RegExpExecArray | null {
  re.lastIndex = i;
  return re.exec(s);
}

/** Text without the \ before its marks, and with what its &…; stand for. */
const unescaped = (s: string): string =>
  s.replace(/\\([!-/:-@[-`{-~])|&(?:#\w+|\w+);/g, (all, mark?: string) => mark ?? entity(at(ENTITY, all, 0)) ?? all);

/** What &copy; or &#169; stands for. */
export const letterNamed = (s: string): string | null => entity(at(ENTITY, s, 0));

function entity(m: RegExpExecArray | null): string | null {
  if (!m) return null;
  if (m[3]) return ENTITIES[m[3]] ?? null;
  const code = m[1] ? Number(m[1]) : parseInt(m[2]!, 16);
  return code && code <= 0x10ffff && (code < 0xd800 || code > 0xdfff) ? String.fromCodePoint(code) : '\ufffd';
}

/** The names &…; can have, as HTML had them first: Latin-1's in order, then the rest. */
const LATIN = 'nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not shy reg macr deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring aelig ccedil egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute ocirc otilde ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml';
const OTHERS = 'quot"amp&lt<gt>apos\'ensp\u2002emsp\u2003thinsp\u2009ndash–mdash—lsquo‘rsquo’sbquo‚ldquo“rdquo”bdquo„dagger†Dagger‡bull•hellip…permil‰prime′Prime″lsaquo‹rsaquo›euro€trade™larr←uarr↑rarr→darr↓harr↔lArr⇐rArr⇒hArr⇔forall∀part∂exist∃empty∅nabla∇isin∈notin∉ni∋prod∏sum∑minus−radic√infin∞and∧or∨cap∩cup∪int∫there4∴sim∼cong≅asymp≈ne≠equiv≡le≤ge≥sub⊂sup⊃sube⊆supe⊇oplus⊕otimes⊗perp⊥sdot⋅lceil⌈rceil⌉lfloor⌊rfloor⌋loz◊spades♠clubs♣hearts♥diams♦OElig\u0152oelig\u0153Scaron\u0160scaron\u0161Yuml\u0178fnof\u0192Alpha\u0391Beta\u0392Gamma\u0393Delta\u0394Epsilon\u0395Zeta\u0396Eta\u0397Theta\u0398Iota\u0399Kappa\u039aLambda\u039bMu\u039cNu\u039dXi\u039eOmicron\u039fPi\u03a0Rho\u03a1Sigma\u03a3Tau\u03a4Upsilon\u03a5Phi\u03a6Chi\u03a7Psi\u03a8Omega\u03a9alpha\u03b1beta\u03b2gamma\u03b3delta\u03b4epsilon\u03b5zeta\u03b6eta\u03b7theta\u03b8iota\u03b9kappa\u03balambda\u03bbmu\u03bcnu\u03bdxi\u03beomicron\u03bfpi\u03c0rho\u03c1sigmaf\u03c2sigma\u03c3tau\u03c4upsilon\u03c5phi\u03c6chi\u03c7psi\u03c8omega\u03c9';
const ENTITIES: Record<string, string> = Object.fromEntries([
  ...LATIN.split(' ').map((name, i) => [name, String.fromCharCode(160 + i)]),
  ...[...OTHERS.matchAll(/([a-z]+\d*)([^a-z\d])/gi)].map((m) => [m[1]!, m[2]!]),
]);

/** What [words] lead to where a text says so further on, by their label. */
export type Targets = ReadonlyMap<string, { href: string; title: string }>;
const NONE: Targets = new Map();

/** A label as they're compared: any case, and one space for any. */
const labelOf = (s: string): string => s.trim().replace(/\s+/g, ' ').toLowerCase().toUpperCase();

/** A footnote's label among the targets, where no link's can be. */
export const noteKey = (label: string): string => `^${labelOf(label)}`;
const NOTE = /\[\^([^\]\s]+)\]/y;
/** The start of a footnote. */
const FOOTNOTE = /^\[\^([^\]\s]+)\]:[ \t]*/;

/** Marks found but not matched yet: `**`, `*`, `_` or `~~`, as many as are left. */
interface Marks {
  kind: 'marks';
  char: string;
  /** Where the first of them is. */
  from: number;
  left: number;
  opens: boolean;
  closes: boolean;
}

/** A [ or ![ that a link or a picture may start with. */
interface Bracket {
  kind: 'bracket';
  picture: boolean;
  /** Where its words start. */
  from: number;
  /** A link can't be in another. */
  off?: boolean;
}

type Found = Inline | Marks | Bracket;

/** Raw text as what it says. It may be several lines, with a break between them. */
export function readInline(s: string, targets: Targets = NONE): Inline[] {
  const out: Found[] = [];
  let text = '';
  /** Runs of backticks with no other as long after them, so they're looked for once. */
  const lone = new Set<number>();
  const lastTag = s.lastIndexOf('>');
  /** Where the open brackets are in `out`. */
  const brackets: number[] = [];
  /** Right after a mark with a \, where no address starts. */
  let past = -1;
  const push = (...xs: Found[]) => {
    if (text) out.push({ kind: 'text', text });
    text = '';
    out.push(...xs);
  };
  let i = 0;
  while (i < s.length) {
    const c = s[i]!;
    if (c === '\\' && PUNCTUATION.test(s[i + 1] ?? '')) {
      text += s[i + 1];
      i += 2;
      if (s[i - 1] !== '(') past = i;
      continue;
    }
    if (c === '\n' || (c === '\\' && s[i + 1] === '\n')) {
      text = text.replace(/[ \t]+$/, '');
      push({ kind: 'break' });
      i += c === '\n' ? 1 : 2;
      while (s[i] === ' ' || s[i] === '\t') i++;
      continue;
    }
    if (c === '`') {
      const run = at(TICKS, s, i)![0];
      const end = lone.has(run.length) ? -1 : closing(s, i + run.length, run.length);
      if (end < 0) lone.add(run.length);
      if (end > i + run.length) {
        const code = s.slice(i + run.length, end).replace(/\n/g, ' ');
        // A space inside both ends is only there to keep a ` off the marks.
        const pad = /^ .*[^ ].* $/.test(code) || /^ [^ ] $/.test(code) ? 1 : 0;
        push({ kind: 'code', text: code.slice(pad, code.length - pad), at: { from: i, to: end + run.length, opens: run.length + pad, closes: run.length + pad } });
        i = end + run.length;
      } else {
        text += run;
        i += run.length;
      }
      continue;
    }
    if (c === '$' && !/[\w$]/.test(s[i - 1] ?? '')) {
      const m = at(MATH, s, i);
      if (m && !(m[3] && PRICE.test(m[3]))) {
        push({ kind: 'math', text: m[0], tex: (m[1] ?? m[2] ?? m[3]!).trim(), large: m[1] !== undefined, at: { from: i, to: i + m[0].length, opens: 0, closes: 0 } });
        i += m[0].length;
        continue;
      }
    }
    if (c === '<' && i < lastTag) {
      const m = at(ANGLED, s, i);
      const href = m && safeUrl(m[2] ? `mailto:${m[2]}` : encoded(m[1]!));
      if (m && href) push({ kind: 'link', href, inside: [{ kind: 'text', text: m[1] ?? m[2]! }], at: { from: i, to: i + m[0].length, opens: 1, closes: 1 } });
      const all = m ?? at(HTML, s, i);
      if (all) {
        // What's in it isn't read, but a line in it still ends.
        if (!href)
          all[0].split('\n').forEach((l, n) => {
            if (n) push({ kind: 'break' });
            text += l;
          });
        i += all[0].length;
        continue;
      }
    }
    if (c === '&') {
      const m = at(ENTITY, s, i);
      const is = entity(m);
      if (is !== null) {
        text += is;
        i += m![0].length;
        continue;
      }
    }
    if (c === '[' && s[i + 1] === '^' && targets.size) {
      const m = at(NOTE, s, i);
      if (m && targets.has(noteKey(m[1]!))) {
        push({ kind: 'note', text: m[0], label: m[1]!, at: { from: i, to: i + m[0].length, opens: 0, closes: 0 } });
        i += m[0].length;
        continue;
      }
    }
    if (c === '[' || (c === '!' && s[i + 1] === '[')) {
      const picture = c === '!';
      i += picture ? 2 : 1;
      push({ kind: 'bracket', picture, from: i });
      brackets.push(out.length - 1);
      continue;
    }
    if (c === ']' && brackets.length) {
      const start = brackets.pop()!;
      const open = out[start] as Bracket;
      const to = open.off ? null : target(s, i + 1, s.slice(open.from, i), targets);
      const place = to && { from: open.from - (open.picture ? 2 : 1), to: to.end, opens: open.picture ? 2 : 1, closes: to.end - i };
      const found = place && (open.picture ? pictureAt(to, place, plainText(s.slice(open.from, i), targets)) : linkAt(to, place));
      if (!found) {
        text += ']';
        i++;
        continue;
      }
      push();
      const inside = pair(out.splice(start + 1));
      out.pop();
      if (found.kind === 'link' && !open.picture) {
        // An address on its own among the words is only text.
        found.inside = plain(inside.flatMap((x) => (x.kind === 'link' && x.bare ? x.inside : [x])));
        // Marks are taken in pairs inside the words, and no link is in another.
        for (let k = brackets.length - 1; k >= 0; k--) {
          const b = out[brackets[k]!] as Bracket;
          if (b.off) break;
          if (!b.picture) b.off = true;
        }
      }
      out.push(found);
      i = to.end;
      continue;
    }
    if (i !== past && /[a-z0-9]/i.test(c) && (i === 0 || /[\s(*_~]/.test(s[i - 1]!))) {
      const url = address(s, i, brackets.length > 0);
      if (url) {
        push({ kind: 'link', href: hrefOf(url), inside: [{ kind: 'text', text: url }], bare: true });
        i += url.length;
        continue;
      }
    }
    if (c === '*' || c === '_' || c === '~') {
      let n = 1;
      while (s[i + n] === c) n++;
      const marks = marksAt(s, i, c, n);
      if (marks) push(marks);
      else text += s.slice(i, i + n);
      i += n;
      continue;
    }
    text += c;
    i++;
  }
  push();
  return pair(out);
}

/** Where the next run of exactly `n` backticks starts, or -1. */
function closing(s: string, from: number, n: number): number {
  const runs = /`+/g;
  runs.lastIndex = from;
  for (let m = runs.exec(s); m; m = runs.exec(s)) if (m[0].length === n) return m.index;
  return -1;
}

interface Target {
  to: string;
  title: string;
  end: number;
}

const DESTINATION = /<((?:\\.|[^<>\\\n])*)>|(?!<)((?:\\.|[^\s()\\]|\\(?=\s|$))*(?:\((?:\\.|[^\s()\\]|\((?:\\.|[^\s()\\])*\))*\)(?:\\.|[^\s()\\])*)*)/y;
const TITLE = /"((?:\\[\s\S]|[^"\\])*)"|'((?:\\[\s\S]|[^'\\])*)'|\(((?:\\[\s\S]|[^()\\])*)\)/y;
const GAP = /[ \t]*(?:\n[ \t]*)?/y;
const LABEL = /\[((?:\\[\s\S]|[^[\]\\]){0,999})\]/y;

/** Where a link or picture goes, by what comes after its words: (address "title"), [label], [] or nothing. */
function target(s: string, i: number, words: string, targets: Targets): Target | null {
  const inline = s[i] === '(' ? addressed(s, i) : null;
  if (inline || !targets.size) return inline;
  const label = at(LABEL, s, i);
  const by = label?.[1]!.trim() ? label[1]! : words;
  const found = by.length < 1000 && targets.get(labelOf(by));
  return found ? { to: found.href, title: found.title, end: label ? i + label[0].length : i } : null;
}

/** (address "title") */
function addressed(s: string, i: number): Target | null {
  const from = i + 1 + at(GAP, s, i + 1)![0].length;
  const m = at(DESTINATION, s, from);
  if (!m) return null;
  let end = from + m[0].length;
  const gap = at(GAP, s, end)![0].length;
  const title = gap ? at(TITLE, s, end + gap) : null;
  if (title) end = title.index + title[0].length;
  end += at(GAP, s, end)![0].length;
  if (s[end] !== ')') return null;
  return { to: unescaped(m[1] ?? m[2]!), title: title ? unescaped(title[1] ?? title[2] ?? title[3]!) : '', end: end + 1 };
}

const linkAt = ({ to, title }: Target, at: Place): Extract<Inline, { kind: 'link' }> | null => {
  const href = linkTo(to);
  return href ? { kind: 'link', href, ...(title && { title }), inside: [], at } : null;
};

/** A picture kept in slate, or a link to one that isn't. */
function pictureAt(to: Target, at: Place, alt: string): Inline | null {
  const file = /^slate-file:([\w-]{1,64})$/.exec(to.to);
  if (file) return { kind: 'picture', file: file[1]!, alt, at };
  const link = linkAt(to, at);
  return link && { ...link, picture: true, inside: [{ kind: 'text', text: alt || link.href }] };
}

/** What a text says without its marks, for a picture's words. */
function plainText(s: string, targets: Targets): string {
  const words = (list: Inline[]): string => list.map((x) => ('inside' in x ? words(x.inside) : x.kind === 'break' ? ' ' : x.kind === 'picture' ? x.alt : x.kind === 'math' ? x.tex : x.kind === 'note' ? '' : x.text)).join('');
  return words(readInline(s, targets));
}

/** Where an address on its own in a text leads. */
const hrefOf = (url: string): string => (/^https?:/i.test(url) ? encoded(url) : /^[^/]+@/.test(url) ? `mailto:${url}` : `https://${url}`);

/** The address written at `i`, without the full stop or bracket that ends the sentence, or a link glued to it. */
function address(s: string, i: number, inBrackets: boolean): string | null {
  const m = at(ADDRESS, s, i) ?? at(MAIL, s, i) ?? at(SITE, s, i);
  if (!m) return null;
  let url = m[0];
  const glued = /!?\[[^[\]]*\](?:\(|\[)/.exec(url);
  if (glued) url = url.slice(0, glued.index);
  const end = inBrackets ? url.indexOf(']') : -1;
  if (end >= 0 && !url.slice(0, end).includes('[')) url = url.slice(0, end);
  for (;;) {
    const was = url;
    url = url.replace(/[.,;:!?*_~'"]+$/, '').replace(/&[a-z\d]+;$/i, '');
    // A bracket that opened before it closes after it.
    if (url.endsWith(')') && url.split(')').length > url.split('(').length) url = url.slice(0, -1);
    if (url === was) break;
  }
  return /^https?:\/\/$|^https?:?\/?$/i.test(url) ? null : url;
}

const isSpace = (c: string | undefined): boolean => c === undefined || /\s/.test(c);
const isMark = (c: string | undefined): boolean => c !== undefined && /[\p{P}\p{S}]/u.test(c);

/** Whether marks can open or close what they're around, by what's beside them; null when neither. */
function marksAt(s: string, i: number, char: string, n: number): Marks | null {
  if (char === '~' && n > 2) return null;
  const before = s[i - 1];
  const after = s[i + n];
  // Two or more can sit right against a word: "**Note:**this". One is more often just a star.
  const loose = char !== '_' && n > 1;
  let opens = !isSpace(after) && (loose || !isMark(after) || isSpace(before) || isMark(before));
  let closes = !isSpace(before) && (loose || !isMark(before) || isSpace(after) || isMark(after));
  // snake_case stays as it is.
  if (char === '_') [opens, closes] = [opens && (!closes || isMark(before)), closes && (!opens || isMark(after))];
  return opens || closes ? { kind: 'marks', char, from: i, left: n, opens, closes } : null;
}

/** Matches opening marks to closing ones, nearest first, the way CommonMark does. */
function pair(list: Found[]): Inline[] {
  const out: Found[] = [];
  const both = (m: Marks) => m.opens && m.closes;
  /** Where to stop looking for what opens a mark, once nothing before it did. */
  const seen: Record<string, number> = {};
  for (const x of list) {
    if (x.kind !== 'marks' || !x.closes) {
      out.push(x);
      continue;
    }
    for (;;) {
      const key = `${x.char}${both(x)}${x.left % 3}`;
      const stop = seen[key] ?? 0;
      let k = out.length - 1;
      for (; k >= stop; k--) {
        const o = out[k]!;
        if (o.kind !== 'marks' || o.char !== x.char || !o.opens || !o.left) continue;
        // ~ goes with ~, and ~~ with ~~.
        if (o.char === '~' && o.left !== x.left) continue;
        if (o.char !== '~' && (both(o) || both(x)) && (o.left + x.left) % 3 === 0 && (o.left % 3 || x.left % 3)) continue;
        break;
      }
      if (k < stop) seen[key] = out.length;
      if (k < stop || !x.left) break;
      const o = out[k] as Marks;
      const n = Math.min(o.left, x.left, 2);
      const inside = plain(out.splice(k + 1));
      o.left -= n;
      x.left -= n;
      x.from += n;
      if (!o.left) out.pop();
      out.push({ kind: x.char === '~' ? 'strike' : n === 2 ? 'strong' : 'em', inside, at: { from: o.from + o.left, to: x.from, opens: n, closes: n } });
    }
    if (x.left) out.push(x);
  }
  return plain(out);
}

/** What's left of marks and brackets that matched nothing is text. */
function plain(list: Found[]): Inline[] {
  const out: Inline[] = [];
  for (const x of list) {
    const now: Inline = x.kind === 'marks' ? { kind: 'text', text: x.char.repeat(x.left) } : x.kind === 'bracket' ? { kind: 'text', text: x.picture ? '![' : '[' } : x;
    const last = out.at(-1);
    if (now.kind === 'text' && last?.kind === 'text') out[out.length - 1] = { kind: 'text', text: last.text + now.text };
    else out.push(now);
  }
  return out;
}

/** Three or more of one mark alone on a line: ---, *** or - - -. */
export const RULE = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;

/** The line code starts on: three backticks or tildes or more, and what language it is. */
const FENCE = /^(`{3,})([^`]*)$|^(~{3,})(.*)$/;
const HEADING = /^(#{1,6})(?:[ \t]+(.*?))??(?:[ \t]+#+)?[ \t]*$/;
/** Under a paragraph, it makes that a heading. */
const UNDERLINE = /^(?:=+|-+)[ \t]*$/;
/** $$ alone or before math that goes on under it, or $$ math $$. */
export const MATH_BLOCK = /^\$\$(?!\$)(?:((?:\\.|[^$\\])+)\$\$[ \t]*|[ \t]*|([^$]*[\\^_=][^$]*))$/;
/** The first line of a quote that's a callout. */
export const CALLOUT = /^\[!(note|tip|important|warning|caution)\][ \t]*$/i;
const BULLET = /^[-*+](?=[ \t]|$)/;
const NUMBER = /^(\d{1,9})([.)])(?=[ \t]|$)/;

/** Whether a line starts something other than a paragraph, whatever is under it. */
export function startsBlock(line: string): boolean {
  const l = line.trimStart();
  return RULE.test(l) || HEADING.test(l) || FENCE.test(l) || l.startsWith('>') || BULLET.test(l) || NUMBER.test(l) || MATH_BLOCK.test(l) || FOOTNOTE.test(l);
}

/** Whether a line under a paragraph makes that a heading. */
export const isUnderline = (line: string): boolean => UNDERLINE.test(line.trim());

/** A table row's cells; \| is a bar in the text, not an edge. */
function cells(row: string): string[] {
  const bare = row.replace(/\\\|/g, '\u0002').trim().replace(/^\|/, '').replace(/\|$/, '');
  return bare.split('|').map((c) => c.replace(/\u0002/g, '|').trim());
}

/** How the line under a table's head (| --- | :-: |) aligns each column, or null where no table starts. */
export function columns(head: string, under: string | undefined): Align[] | null {
  if (!head.includes('|') || !under?.includes('|')) return null;
  const marks = cells(under);
  if (marks.length !== cells(head).length || !marks.every((m) => /^:?-+:?$/.test(m))) return null;
  return marks.map((m) => (m.endsWith(':') ? (m.startsWith(':') ? 'center' : 'right') : m.startsWith(':') ? 'left' : null));
}

/** How far in a line starts when it goes on from column `col`; a tab reaches the next fourth one. */
function indent(line: string, col = 0): number {
  let n = 0;
  for (const c of line) {
    if (c === '\t') n += 4 - ((col + n) % 4);
    else if (c === ' ') n++;
    else break;
  }
  return n;
}

const unspaced = (line: string): string => line.replace(/^[ \t]+/, '');

/** What's left of a line on its way through the quotes and items around it, and the column it goes on from. */
class Line {
  private col = 0;

  constructor(public rest: string) {}

  /** How far in it starts. */
  get in(): number {
    return indent(this.rest, this.col);
  }

  get blank(): boolean {
    return !unspaced(this.rest);
  }

  /** Takes off this many columns of space, or as many as there are. */
  space(n: number): void {
    while (n > 0 && /^[ \t]/.test(this.rest)) {
      const wide = this.rest[0] === ' ' ? 1 : 4 - (this.col % 4);
      // What's left of a tab is as many spaces.
      this.rest = ' '.repeat(Math.max(0, wide - n)) + this.rest.slice(1);
      this.col += Math.min(wide, n);
      n -= wide;
    }
  }

  /** Takes off its first letters. */
  take(n: number): void {
    this.rest = this.rest.slice(n);
    this.col += n;
  }
}

/** The text itself, or a quote or an item in it that lines still go into. */
interface Open {
  kind: 'text' | 'quote' | 'item' | 'note';
  inside: Block[];
  /** A quote's own block, for what kind it turns out to be. */
  quote?: Extract<Block, { kind: 'quote' }>;
  /** An item's: how far in its mark is, and its text. */
  edge?: number;
  offset?: number;
  ordered?: boolean;
}

/** The paragraph, code or table that lines go into now. */
type Leaf =
  | { kind: 'paragraph'; into: Open; lines: string[] }
  | { kind: 'fence'; into: Open; lines: string[]; info: string; end: RegExp; in: number }
  | { kind: 'code'; into: Open; lines: string[] }
  /** Between $$ and $$. Until it's closed it may turn out to be only text. */
  | { kind: 'math'; into: Open; lines: string[]; raw: string[] }
  | { kind: 'table'; into: Open; align: Align[]; rows: Inline[][][] };

/** Quotes and items this deep are no longer drawn, only their text. */
const DEEPEST = 20;

/** A text as the blocks it's made of. */
export function readMarkdown(src: string): Block[] {
  const doc: Open = { kind: 'text', inside: [] };
  /** What lines go into now, outermost first, and the text that isn't in it yet. */
  const now: { open: Open[]; leaf: Leaf | null } = { open: [doc], leaf: null };

  /** Words are read once every [label]: … is known. */
  const targets = new Map<string, { href: string; title: string }>();
  const later: (() => void)[] = [];
  const words = (text: string): Inline[] => {
    const out: Inline[] = [];
    later.push(() => out.push(...readInline(text, targets)));
    return out;
  };
  /** A paragraph without the definitions it starts with, which go in before it. */
  const defined = ({ into, lines }: { into: Open; lines: string[] }): string => {
    let text = lines.join('\n').trimEnd();
    for (let d = definition(text); d; d = definition(text)) {
      if (!targets.has(d.label)) targets.set(d.label, d);
      into.inside.push({ kind: 'definition', text: text.slice(0, d.end).trim().replace(/\s*\n\s*/g, ' ') });
      text = text.slice(d.end);
    }
    return text;
  };

  const close = () => {
    const { leaf } = now;
    now.leaf = null;
    if (!leaf || leaf.kind === 'table') return;
    if (leaf.kind === 'paragraph') {
      const { quote } = leaf.into;
      const callout = quote && !quote.inside.length && !quote.callout ? CALLOUT.exec(leaf.lines[0]!) : null;
      if (quote && callout) {
        quote.callout = callout[1]!.toLowerCase() as Callout;
        leaf.lines.shift();
      }
      const text = defined(leaf);
      if (text) leaf.into.inside.push({ kind: 'paragraph', text: words(text) });
      return;
    }
    if (leaf.kind === 'math') {
      const text = leaf.raw.join('\n').trim();
      return void leaf.into.inside.push({ kind: 'paragraph', text: words(text) });
    }
    if (leaf.kind === 'code') while (!leaf.lines.at(-1)!.trim()) leaf.lines.pop();
    leaf.into.inside.push({ kind: 'code', info: leaf.kind === 'fence' ? leaf.info : '', text: leaf.lines.join('\n') });
  };

  const read = (line: Line): void => {
    const deep = matching(line, now);
    const all = deep === now.open.length;

    if (all && now.leaf?.kind === 'fence') {
      if (line.in <= 3 && now.leaf.end.test(unspaced(line.rest))) close();
      else {
        line.space(now.leaf.in);
        now.leaf.lines.push(line.rest);
      }
      return;
    }
    if (all && now.leaf?.kind === 'math' && !line.blank) {
      const { into, lines, raw } = now.leaf;
      const end = /^(.*?)\$\$[ \t]*$/.exec(line.rest);
      raw.push(unspaced(line.rest));
      if (!end) return void lines.push(line.rest);
      if (end[1]!.trim()) lines.push(end[1]!);
      now.leaf = null;
      into.inside.push({ kind: 'code', info: 'math', text: lines.join('\n'), dollars: 'lines' });
      return;
    }
    if (all && now.leaf?.kind === 'code' && (line.blank || line.in > 3)) {
      line.space(4);
      now.leaf.lines.push(line.rest);
      return;
    }

    // Whatever this line isn't in ends once something new starts.
    let isNew = false;
    const start = (): Block[] => {
      if (!isNew) {
        close();
        now.open.length = deep;
      }
      isNew = true;
      return now.open.at(-1)!.inside;
    };

    while (!line.blank && !(now.leaf?.kind === 'paragraph' && line.in > 3)) {
      const into = () => now.open.at(-1)!;
      if (line.in > 3) {
        start();
        line.space(4);
        now.leaf = { kind: 'code', into: into(), lines: [line.rest] };
        return;
      }
      const rest = unspaced(line.rest);
      const canOpen = now.open.length <= DEEPEST;
      if (rest.startsWith('>') && canOpen) {
        const inside: Block[] = [];
        const quote = { kind: 'quote' as const, inside };
        start().push(quote);
        now.open.push({ kind: 'quote', inside, quote });
        quoted(line);
        continue;
      }
      const note = canOpen ? FOOTNOTE.exec(rest) : null;
      if (note) {
        const inside: Block[] = [];
        start().push({ kind: 'footnote', label: note[1]!, inside });
        const key = noteKey(note[1]!);
        if (!targets.has(key)) targets.set(key, { href: '', title: '' });
        now.open.push({ kind: 'note', inside });
        line.space(3);
        line.take(note[0].length);
        continue;
      }
      const heading = HEADING.exec(rest);
      if (heading) {
        start().push({ kind: 'heading', level: heading[1]!.length, text: words(heading[2] ?? '') });
        return;
      }
      const fence = FENCE.exec(rest);
      if (fence) {
        const mark = (fence[1] ?? fence[3])!;
        start();
        now.leaf = { kind: 'fence', into: into(), lines: [], info: (fence[2] ?? fence[4])!.trim(), end: new RegExp(`^${mark[0]}{${mark.length},}[ \\t]*$`), in: line.in };
        return;
      }
      const math = MATH_BLOCK.exec(rest);
      if (math) {
        const inside = start();
        if (math[1]) inside.push({ kind: 'code', info: 'math', text: math[1].trim(), dollars: 'line' });
        else now.leaf = { kind: 'math', into: into(), lines: math[2] ? [math[2]] : [], raw: [rest] };
        return;
      }
      /** The paragraph this is right under. */
      const above = all && !isNew && now.leaf?.kind === 'paragraph' ? now.leaf : null;
      const align = above && columns(above.lines.at(-1)!, rest);
      if (align) {
        const rows = [row(above.lines.pop()!, align, words)];
        if (!above.lines.length) now.leaf = null;
        start().push({ kind: 'table', align, rows });
        now.leaf = { kind: 'table', into: into(), align, rows };
        return;
      }
      if (above && UNDERLINE.test(rest)) {
        const text = defined(above);
        above.lines = text ? [text] : [];
        now.leaf = null;
        // Only definitions were there: this starts a paragraph.
        if (!text && rest[0] === '=') break;
        if (text) {
          start().push({ kind: 'heading', level: rest[0] === '=' ? 1 : 2, text: words(text.replace(/[ \t]*\n/g, ' ')) });
          return;
        }
      }
      // Before lists, since "- - -" starts like one.
      if (RULE.test(rest)) {
        start().push({ kind: 'rule' });
        return;
      }
      const number = NUMBER.exec(rest);
      const mark = number?.[0] ?? BULLET.exec(rest)?.[0];
      if (!mark || !canOpen) break;
      // In the middle of a paragraph, a number that isn't 1 is more often a year.
      if (above && (!rest.slice(mark.length).trim() || (number && Number(number[1]) !== 1))) break;
      const { open, hasBox } = itemIn(start(), line, mark, number ? Number(number[1]) : null);
      now.open.push(open);
      // After a box there's only text.
      if (hasBox) break;
    }

    if (line.blank) start();
    // Further out than the paragraph it's under, it still goes on with that.
    else if (now.leaf?.kind === 'paragraph') now.leaf.lines.push(unspaced(line.rest));
    else if (all && now.leaf?.kind === 'table') now.leaf.rows.push(row(line.rest, now.leaf.align, words));
    else {
      start();
      now.leaf = { kind: 'paragraph', into: now.open.at(-1)!, lines: [unspaced(line.rest)] };
    }
  };

  // The control characters are what cells() holds places with.
  for (const text of src.replace(/[\u0000-\u0002]/g, '').replace(/\r\n?/g, '\n').replace(/\n$/, '').split('\n')) read(new Line(text));
  close();
  for (const read of later) read();
  return doc.inside;
}

/** How many of the open quotes and items a line is in. Takes off what puts it there. */
function matching(line: Line, { open, leaf }: { open: Open[]; leaf: Leaf | null }): number {
  let deep = 1;
  for (; deep < open.length; deep++) {
    const o = open[deep]!;
    if (o.kind === 'quote') {
      if (line.in > 3 || !unspaced(line.rest).startsWith('>')) break;
      quoted(line);
    } else if (o.kind === 'note') {
      if (!line.blank && line.in < 4) break;
      line.space(4);
    } else if (line.blank) {
      // An item's text can start on the line under its mark, but no further down.
      if (!o.inside.length && leaf?.into !== o) break;
    } else {
      // Under "1. a", two spaces are often enough for whoever wrote it.
      if (o.ordered && line.in < o.offset! && line.in >= o.edge! + 2 && BULLET.test(unspaced(line.rest))) o.offset = line.in;
      if (line.in < o.offset!) break;
      line.space(o.offset!);
    }
  }
  return deep;
}

/** Takes off a quote's mark, and the space after it. */
function quoted(line: Line): void {
  line.space(3);
  line.take(1);
  line.space(1);
}

/** The item that starts here, put in the list it goes on with or in a new one. */
function itemIn(inside: Block[], line: Line, mark: string, number: number | null): { open: Open; hasBox: boolean } {
  const edge = line.in;
  line.space(edge);
  line.take(mark.length);
  // Five spaces or more after it: the item starts with code.
  const gap = line.blank || line.in > 4 ? 1 : line.in;
  line.space(gap);
  const box = /^\[([ xX])\](?:[ \t]+|$)/.exec(line.rest);
  if (box) line.take(box[0].length);
  const item: ListItem = { done: box ? box[1] !== ' ' : null, inside: [] };
  const [ordered, sign] = [number !== null, mark.at(-1)!];
  const last = inside.at(-1);
  if (last?.kind === 'list' && last.ordered === ordered && last.mark === sign) last.items.push(item);
  else inside.push({ kind: 'list', ordered, start: number ?? 1, mark: sign, items: [item] });
  return { open: { kind: 'item', inside: item.inside, edge, offset: edge + mark.length + gap, ordered }, hasBox: !!box };
}

function row(text: string, align: Align[], words: (text: string) => Inline[]): Inline[][] {
  const cs = cells(text);
  return align.map((_, c) => words(cs[c] ?? ''));
}

/** The [label]: address "title" a text starts with, and where it ends. */
export function definition(text: string): { label: string; href: string; title: string; end: number } | null {
  if (text[0] !== '[' || text[1] === '^') return null;
  const label = at(LABEL, text, 0);
  if (!label?.[1]!.trim() || text[label[0].length] !== ':') return null;
  const from = label[0].length + 1;
  const m = at(DESTINATION, text, from + at(GAP, text, from)![0].length);
  const href = m && linkTo(unescaped(m[1] ?? m[2]!));
  if (!m || !href) return null;
  const to = m.index + m[0].length;
  const lineEnd = (i: number) => at(/[ \t]*(?:\n|$)/y, text, i);
  const gap = at(GAP, text, to)![0].length;
  const title = gap ? at(TITLE, text, to + gap) : null;
  const after = title && lineEnd(title.index + title[0].length);
  if (after) return { label: labelOf(label[1]!), href, title: unescaped(title[1] ?? title[2] ?? title[3]!), end: after.index + after[0].length };
  const end = lineEnd(to);
  return end && { label: labelOf(label[1]!), href, title: '', end: end.index + end[0].length };
}

/** Names the language of code for what colors it (color-code.ts), as every reader of Markdown does. */
const languageClass = (info: string): string => (/^\S/.test(info) && info !== 'math' && info !== 'mermaid' ? ` class="language-${escapeHtml(unescaped(/^\S+/.exec(info)![0]))}"` : '');

const TAG = { strong: 'strong', em: 'em', strike: 'del' } as const;

/** Names the math for what draws it (draw-math.ts); until then its source shows. */
const mathIn = (tex: string, large: boolean): string => `data-math="${large ? 'large' : 'line'}" data-tex="${escapeHtml(tex)}"`;

function inlineHtml(list: Inline[]): string {
  return list
    .map((x) => {
      switch (x.kind) {
        case 'text':
          return escapeHtml(x.text);
        case 'code':
          return `<code>${escapeHtml(x.text)}</code>`;
        case 'break':
          return '<br>';
        case 'math':
          return `<span ${mathIn(x.tex, x.large)}>${escapeHtml(x.text)}</span>`;
        case 'note':
          return `<sup>${escapeHtml(x.label)}</sup>`;
        case 'picture':
          return `<img data-file="${x.file}" alt="${escapeHtml(x.alt)}">`;
        case 'link':
          return `<a href="${escapeHtml(x.href)}"${x.title ? ` title="${escapeHtml(x.title)}"` : ''} target="_blank" rel="noopener noreferrer">${inlineHtml(x.inside)}</a>`;
        default:
          return `<${TAG[x.kind]}>${inlineHtml(x.inside)}</${TAG[x.kind]}>`;
      }
    })
    .join('');
}

/** Markdown as safe HTML. */
export function renderMarkdown(src: string): string {
  return blocksHtml(readMarkdown(src));
}

function blocksHtml(list: Block[]): string {
  return list
    .map((b) => {
      switch (b.kind) {
        case 'heading':
          // mica's prose gives h1, h2 and h3 a size each, and h4 to h6 h3's.
          return `<h${b.level}>${inlineHtml(b.text)}</h${b.level}>`;
        case 'paragraph':
          return `<p>${inlineHtml(b.text)}</p>`;
        case 'definition':
          return '';
        case 'footnote':
          return `<div class="footnote" data-n="${escapeHtml(b.label)}">${blocksHtml(b.inside)}</div>`;
        case 'rule':
          return '<hr>';
        case 'code':
          return `<pre${b.info === 'math' ? ` ${mathIn(b.text, true)}` : b.info === 'mermaid' ? ' class="diagram"' : ''}><code${languageClass(b.info)}>${escapeHtml(b.text)}</code></pre>`;
        case 'quote':
          return b.callout
            ? `<blockquote class="callout ${b.callout}"><p class="callout-title">${CALLOUTS[b.callout]}</p>${blocksHtml(b.inside)}</blockquote>`
            : `<blockquote>${blocksHtml(b.inside)}</blockquote>`;
        case 'table': {
          const row = (tag: string, cs: Inline[][]) =>
            `<tr>${cs.map((c, n) => `<${tag}${b.align[n] === 'center' || b.align[n] === 'right' ? ` align="${b.align[n]}"` : ''}>${inlineHtml(c)}</${tag}>`).join('')}</tr>`;
          const [head, ...rest] = b.rows;
          return `<table><thead>${row('th', head!)}</thead>${rest.length ? `<tbody>${rest.map((r) => row('td', r)).join('')}</tbody>` : ''}</table>`;
        }
        case 'list': {
          const tag = b.ordered ? 'ol' : 'ul';
          return `<${tag}${b.start === 1 ? '' : ` start="${b.start}"`}>${b.items.map(itemHtml).join('')}</${tag}>`;
        }
      }
    })
    .join('');
}

function itemHtml(it: ListItem): string {
  // An item's own text is one with it.
  const [first] = it.inside;
  const text = first?.kind === 'paragraph' ? inlineHtml(first.text) + blocksHtml(it.inside.slice(1)) : blocksHtml(it.inside);
  return it.done === null ? `<li>${text}</li>` : `<li class="task"><input type="checkbox" disabled${it.done ? ' checked' : ''}> ${text}</li>`;
}
