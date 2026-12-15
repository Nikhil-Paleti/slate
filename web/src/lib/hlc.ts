// Hybrid logical clocks, the same as the server's (src/hlc.rs). The text
// form `0001733450000000-00000-<node>` sorts like the clock, so clocks are
// compared as plain strings.

const MAX_COUNTER = 99_999;

export interface Stamp {
  ms: number;
  counter: number;
  node: string;
}

export function format(s: Stamp): string {
  return `${String(s.ms).padStart(16, '0')}-${String(s.counter).padStart(5, '0')}-${s.node}`;
}

export function parse(text: string): Stamp | null {
  const m = /^(\d{16})-(\d{5})-([A-Za-z0-9_-]{1,64})$/.exec(text);
  if (!m) return null;
  return { ms: Number(m[1]), counter: Number(m[2]), node: m[3]! };
}

/** Milliseconds encoded in a clock's text, 0 if it doesn't parse. */
export function msOf(text: string): number {
  return parse(text)?.ms ?? 0;
}

export class Clock {
  ms = 0;
  counter = 0;
  /**
   * Added to this device's clock: the server's time minus ours, once a
   * sync has heard it and it's far off. The server refuses changes stamped
   * more than 5 minutes ahead, so a device with a wrong clock stamps by the
   * server's time instead.
   */
  offset = 0;

  constructor(readonly node: string) {}

  /** The time, corrected by the server's when this device's is off. */
  now(): number {
    return Date.now() + this.offset;
  }

  /** A stamp for a local change. */
  tick(wall = this.now()): string {
    if (wall > this.ms) {
      this.ms = wall;
      this.counter = 0;
    } else {
      this.bump();
    }
    return format(this);
  }

  /** Moves past a clock seen from another device. */
  observe(text: string, wall = this.now()): void {
    const seen = parse(text);
    if (!seen) return;
    const ms = Math.max(wall, this.ms, seen.ms);
    if (ms === this.ms && ms === seen.ms) {
      this.counter = Math.max(this.counter, seen.counter);
      this.bump();
    } else if (ms === this.ms) {
      this.bump();
    } else if (ms === seen.ms) {
      this.ms = ms;
      this.counter = seen.counter;
      this.bump();
    } else {
      this.ms = ms;
      this.counter = 0;
    }
  }

  private bump(): void {
    if (this.counter >= MAX_COUNTER) {
      this.ms += 1;
      this.counter = 0;
    } else {
      this.counter += 1;
    }
  }
}
