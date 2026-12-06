// The person's own order of issues, kept in each issue's `position`: short
// strings that sort in the order wanted, so moving one card changes only
// that card. `between` makes a string that sorts between two others.

const DIGITS = '0123456789abcdefghijklmnopqrstuvwxyz';
const BASE = DIGITS.length;

/**
 * A key that sorts after `a` and before `b` (`''` is the start, `null` the
 * end). Keys it makes never end in '0', so there's always room between two
 * of them. Returns null when there's no room, e.g. around keys written by
 * hand; renumber then.
 */
export function between(a: string, b: string | null): string | null {
  if (b !== null && !(a < b)) return null;
  if (![...a, ...(b ?? '')].every((c) => DIGITS.includes(c))) return null;
  let out = '';
  let upper = b;
  for (let i = 0; i < 64; i++) {
    const da = i < a.length ? DIGITS.indexOf(a[i]!) : 0;
    const db = upper !== null && i < upper.length ? DIGITS.indexOf(upper[i]!) : BASE;
    if (da === db) {
      out += DIGITS[da];
      continue;
    }
    const mid = Math.floor((da + db) / 2);
    if (mid > da) return check(a, out + DIGITS[mid], b);
    // Next to each other: keep a's digit and look past it with no upper limit.
    out += DIGITS[da];
    upper = null;
  }
  return null;
}

function check(a: string, key: string, b: string | null): string | null {
  return a < key && (b === null || key < b) && key.length <= 64 ? key : null;
}

/** Fresh, evenly spread keys for n items in order. */
export function spread(n: number): string[] {
  const width = n < 30 ? 2 : n < 1200 ? 3 : 4;
  const room = BASE ** width;
  return Array.from({ length: n }, (_, k) => {
    let v = Math.round(((k + 1) * room) / (n + 1));
    let s = '';
    for (let d = 0; d < width; d++) {
      s = DIGITS[v % BASE] + s;
      v = Math.floor(v / BASE);
    }
    // Keep the "never ends in 0" promise.
    return s.endsWith('0') ? s.slice(0, -1) + '1' : s;
  });
}

/**
 * New positions after moving `id` to `index` in a column listed in its
 * current order (with or without `id`). Usually one change; when the
 * neighbours leave no room, the whole column is renumbered.
 */
export function placeAt(
  column: readonly { id: string; position: string }[],
  id: string,
  index: number,
): Map<string, string> {
  const others = column.filter((c) => c.id !== id);
  const at = Math.max(0, Math.min(index, others.length));
  const before = at > 0 ? others[at - 1]!.position : '';
  const after = at < others.length ? others[at]!.position : null;
  const key = between(before, after);
  // A start-of-list key between '' and '' isn't room: renumber.
  if (key !== null && !(at > 0 && before === '')) return new Map([[id, key]]);
  const order = [...others.slice(0, at).map((c) => c.id), id, ...others.slice(at).map((c) => c.id)];
  const keys = spread(order.length);
  const current = new Map(column.map((c) => [c.id, c.position]));
  const out = new Map<string, string>();
  order.forEach((cid, k) => {
    if (current.get(cid) !== keys[k]) out.set(cid, keys[k]!);
  });
  return out;
}
