// The browser's own Back (and a phone's swipe back) closes an open task, or
// goes back to the task it was opened from, and closes Settings. Each one
// opened over the page adds one entry to the browser's history, and closing
// it takes the entry away again, so Back never lands on a page that's
// already been left.

/** The part of `window.history` this needs. */
export type Past = Pick<History, 'state' | 'pushState' | 'replaceState' | 'go'>;

export class Levels {
  /** The timer that ends a trip back that never happened; set while one is under way. */
  #leaving: ReturnType<typeof setTimeout> | null = null;

  constructor(private past: Past) {}

  /** How many things open over the page deep the browser's history is now. */
  get #depth(): number {
    return (this.past.state as { slate?: number } | null)?.slate ?? 0;
  }

  /** Brings the browser's history to `want` of them deep, with `path` in the address bar. */
  sync(want: number, path: string): void {
    // On the way back already: `popped` says when it's there, and the app asks again.
    if (this.#leaving !== null) return;
    const have = this.#depth;
    if (want > have) this.past.pushState({ slate: have + 1 }, '', path);
    else if (want < have) {
      // With nothing to go back to (a copied tab), no event comes: carry on from here.
      this.#leaving = setTimeout(() => {
        this.#leaving = null;
        this.past.replaceState({ slate: want }, '', path);
      }, 500);
      this.past.go(want - have);
    } else if (location.pathname !== path) this.past.replaceState(this.past.state, '', path);
  }

  /**
   * On a popstate, with `want` of them open: how many of them he went back
   * out of, below zero when he went forward again, and 0 when the move was
   * this app's own.
   */
  popped(want: number): number {
    if (this.#leaving !== null) {
      clearTimeout(this.#leaving);
      this.#leaving = null;
      return 0;
    }
    return want - this.#depth;
  }
}
