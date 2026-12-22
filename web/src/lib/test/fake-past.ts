// A browser history for tests: it keeps its own entries, moves at once, and
// puts each one's address in the test page's address bar.
import type { Past } from '../past';

export function fakePast(): Past & { entries: { state: unknown; path: string }[]; at: number } {
  const show = (path: string) => window.history.replaceState(null, '', path);
  return {
    entries: [{ state: null, path: location.pathname }],
    at: 0,
    get state() {
      return this.entries[this.at]!.state;
    },
    pushState(state, _title, path) {
      this.entries = [...this.entries.slice(0, this.at + 1), { state, path: String(path) }];
      this.at++;
      show(String(path));
    },
    replaceState(state, _title, path) {
      this.entries[this.at] = { state, path: String(path) };
      show(String(path));
    },
    go(by = 0) {
      const to = this.at + by;
      if (to < 0 || to >= this.entries.length) return;
      this.at = to;
      show(this.entries[to]!.path);
      window.dispatchEvent(new Event('popstate'));
    },
  };
}
