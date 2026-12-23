// Keeps the replica and the server in step: push the outbox, then pull
// what's new, one cycle at a time. A cycle runs after every local edit,
// when the change stream says the server moved, when the app comes back to
// the foreground or gets focus, and on a backoff timer while offline.

import { Api, HttpError, SignedOut } from './api';
import { parse } from './hlc';
import type { OutboxItem } from './persist';
import type { Replica } from './replica.svelte';
import type { Change, LoggedChange } from './types';

/** Most changes in one push; the server takes up to 1000. */
const PUSH_BATCH = 500;
/**
 * Most bytes in one push. The server refuses bodies over 2 MB, and one
 * long description can be 400 KB, so a count alone isn't enough.
 */
const PUSH_BYTES = 1_000_000;
const MAX_BACKOFF_MS = 60_000;
/** A device clock this far off the server's is corrected by it. */
const CLOCK_SLACK_MS = 30_000;
/**
 * The server sends an event at least every 20 s, a `ping` when nothing
 * changed. A stream this long without one is dead (a proxy or a sleeping
 * laptop cut it without the browser noticing), and opens again.
 */
export const STREAM_SILENT_MS = 60_000;
/** How often the stream's silence is checked. */
const STREAM_CHECK_MS = 15_000;

/** stopped: this tab let go of the device copy, couldn't open it, or is older than the server, and needs a reload. */
export type Connection = 'connecting' | 'online' | 'offline' | 'signed-out' | 'stopped';

export interface SyncHooks {
  /** The login service no longer knows this browser. */
  signedOut(): void;
  /** Something the person should know, like a change the server refused. */
  problem(message: string): void;
  /**
   * The server moved on to a newer API than this app speaks. Nothing here is
   * lost: changes stay in the outbox, and the app that a reload brings sends them.
   */
  outdated(message: string): void;
  /** A cycle finished with the device and server in step. */
  synced?(): void;
}

/**
 * Opens the change stream; returns a function that closes it. `onPing`
 * hears the server's keep-alive, so a quiet stream can be told from a dead one.
 */
export type StreamOpener = (
  onCursor: (cursor: number) => void,
  onClosed: () => void,
  onPing: () => void,
) => () => void;

export class Sync {
  connection = $state<Connection>('connecting');
  /** When the last cycle finished, Unix ms. */
  syncedAt = $state<number | null>(null);

  private running = false;
  private again = false;
  private backoff = 0;
  private retryTimer: ReturnType<typeof setTimeout> | null = null;
  private closeStream: (() => void) | null = null;
  /** When the stream last sent anything, Unix ms. */
  private heard = 0;
  private watchdog: ReturnType<typeof setInterval> | null = null;
  private stopped = false;
  private toldClock = false;

  constructor(
    private replica: Replica,
    private api: Api,
    private hooks: SyncHooks,
    private openStream: StreamOpener | null = browserStream,
  ) {
    replica.onLocalEdit = () => this.request();
  }

  /** Runs a first cycle and starts listening for changes. */
  async start(): Promise<void> {
    await this.cycle();
    this.listen();
    if (typeof window !== 'undefined') {
      for (const e of WINDOW_WAKES) window.addEventListener(e, this.wake);
      document.addEventListener('visibilitychange', this.wake);
    }
  }

  private wake = (): void => {
    if (document.visibilityState !== 'visible') return;
    this.request();
    // Back from sleep, the watchdog may not have run yet.
    this.checkStream();
  };

  stop(): void {
    this.stopped = true;
    this.dropStream();
    if (this.retryTimer) clearTimeout(this.retryTimer);
    if (typeof window !== 'undefined') {
      for (const e of WINDOW_WAKES) window.removeEventListener(e, this.wake);
      document.removeEventListener('visibilitychange', this.wake);
    }
  }

  /** Asks for a cycle; runs one now, or right after the current one. */
  request(): void {
    if (this.stopped || this.connection === 'signed-out') return;
    if (this.running) {
      this.again = true;
      return;
    }
    void this.cycle();
  }

  /** Push, then pull. Never throws. */
  async cycle(): Promise<void> {
    if (this.running) {
      this.again = true;
      return;
    }
    this.running = true;
    try {
      do {
        this.again = false;
        const rebuild = await this.push();
        if (rebuild) await this.rebuild();
        else await this.pullOrRestart();
      } while (this.again && !this.stopped);
      this.connection = 'online';
      this.syncedAt = Date.now();
      this.backoff = 0;
      this.hooks.synced?.();
    } catch (e) {
      if (e instanceof SignedOut) {
        this.connection = 'signed-out';
        this.stop();
        this.hooks.signedOut();
      } else if (e instanceof HttpError && e.status === 426) {
        // Said also after a while offline, which is what an upgrade looks like from here.
        this.connection = 'stopped';
        this.stop();
        this.hooks.outdated(e.message);
      } else {
        // A 4xx won't fix itself on retry; say so once, then keep trying in
        // case the server is updated.
        if (e instanceof HttpError && e.status < 500 && this.connection !== 'offline') {
          this.hooks.problem(`slate refused to sync: ${e.message}`);
        }
        this.connection = 'offline';
        this.retryLater();
      }
    } finally {
      this.running = false;
    }
    // Asked for while the last pass was wrapping up.
    if (this.again && this.connection === 'online') this.request();
  }

  /**
   * Pushes the outbox. A refused change's field goes back to what it was
   * before; returns whether that couldn't be done for some, or a change was
   * stamped again by the server's clock, and the copy needs pulling again.
   */
  private async push(): Promise<boolean> {
    const refused: OutboxItem[] = [];
    let restamped = false;
    let maxBytes = PUSH_BYTES;
    // Stamped again by the server's time once; refused again means dropped.
    const again = new Set<number>();
    let restored = true;
    try {
      while (this.replica.outbox.length) {
        // Changes carry the clock of the tab that made them, and go up under
        // that tab's name, one tab at a time: other tabs' leftovers included.
        const nodeOf = (hlc: string) => parse(hlc)?.node ?? this.replica.clientId;
        const node = nodeOf(this.replica.outbox[0]!.hlc);
        const mine = this.replica.outbox.filter((i) => nodeOf(i.hlc) === node);
        const changes = takeBatch(mine, maxBytes);
        const batch = mine.slice(0, changes.length);
        let results, now;
        try {
          ({ results, now } = await this.api.push(node, changes));
        } catch (e) {
          if (e instanceof HttpError && e.status === 413) {
            // Too big for something on the way: send less at a time.
            if (changes.length > 1) {
              maxBytes = Math.floor(maxBytes / 2);
              continue;
            }
            // One change alone is too big, and always will be: drop it, or it
            // holds back everything after it, and put back what was there.
            this.replica.settle(batch.map((i) => i.n));
            this.hooks.problem("slate didn't save a change: it was too big to save");
            refused.push(...batch);
            continue;
          }
          throw e;
        }
        this.heardTime(now);
        const messages = new Set<string>();
        const skewed: typeof batch = [];
        results.forEach((r, i) => {
          if (r.result !== 'rejected') return;
          const item = batch[i]!;
          if (r.code === 'clock_skew' && !again.has(item.n)) {
            skewed.push(item);
          } else {
            messages.add(r.message);
            refused.push(item);
          }
        });
        // Accepted and stale are done; refused ones are dropped, and their
        // fields go back below.
        this.replica.settle(batch.map((i) => i.n));
        for (const i of this.replica.requeue(skewed)) again.add(i.n);
        // Rows keep the stamps from the clock that ran ahead until a rebuild.
        if (skewed.length) restamped = true;
        for (const m of messages) this.hooks.problem(`slate didn't save a change: ${m}`);
        if (skewed.length && !this.toldClock) {
          this.toldClock = true;
          this.hooks.problem(
            "This device's clock is more than 5 minutes ahead, so slate stamped your edits by the server's time. Setting the clock right fixes it.",
          );
        }
      }
    } finally {
      // Refused before a failed request too: put those back now.
      restored = this.replica.restore(refused);
    }
    return !restored || restamped;
  }

  /**
   * Pulls; if the server no longer knows this device's cursor (its data
   * was restored from a backup), starts over from its copy instead.
   */
  private async pullOrRestart(): Promise<void> {
    try {
      await this.pull();
    } catch (e) {
      if (!(e instanceof HttpError && e.status === 409)) throw e;
      await this.rebuild();
      this.hooks.problem(
        "slate's server data was restored from a backup, so this device reloaded it. Edits that hadn't synced yet are kept.",
      );
    }
  }

  /** Takes the server's clock from an answer, if this device's is far off. */
  private heardTime(now: number | undefined): void {
    if (now === undefined) return;
    const offset = now - Date.now();
    this.replica.clock.offset = Math.abs(offset) > CLOCK_SLACK_MS ? offset : 0;
  }

  private async pull(): Promise<void> {
    // The first pull is everything there is: nothing in it is news.
    const trackAgents = this.replica.cursor > 0;
    for (;;) {
      const page = await this.api.pull(this.replica.cursor);
      this.heardTime(page.now);
      this.applyPage(page.changes, trackAgents);
      // Rows first, so a reload never finds a cursor past rows it lacks.
      await this.replica.flush();
      this.replica.setCursor(page.cursor);
      if (!page.more) break;
    }
  }

  private applyPage(changes: LoggedChange[], trackAgents: boolean): void {
    for (const c of changes) this.replica.applyRemote(c, trackAgents);
  }

  /**
   * Starts over from the server's copy, keeping what's still in the outbox.
   * Used after the server's data was restored, after changes were stamped
   * again by its clock, and after a refused change that can't be put back
   * by itself.
   */
  private async rebuild(): Promise<void> {
    await this.replica.clear();
    await this.pull();
    this.replica.replayOutbox();
  }

  private retryLater(): void {
    if (this.stopped || this.retryTimer) return;
    this.backoff = Math.min(this.backoff ? this.backoff * 2 : 2000, MAX_BACKOFF_MS);
    this.retryTimer = setTimeout(() => {
      this.retryTimer = null;
      this.request();
    }, this.backoff);
  }

  private listen(): void {
    if (!this.openStream || this.stopped) return;
    this.heard = Date.now();
    this.closeStream = this.openStream(
      (cursor) => {
        this.heard = Date.now();
        // Behind means news; ahead of the server means its data was
        // restored, and a cycle finds out.
        if (cursor !== this.replica.cursor) this.request();
      },
      () => {
        // The server turned the stream away; a cycle finds out why (often
        // a sign-in), then the stream opens again.
        this.dropStream();
        this.request();
        setTimeout(() => this.listen(), 5000);
      },
      () => {
        this.heard = Date.now();
      },
    );
    this.watchdog = setInterval(() => this.checkStream(), STREAM_CHECK_MS);
  }

  /** Opens the stream again if it has gone quiet for too long. */
  private checkStream(): void {
    if (!this.closeStream || this.stopped) return;
    if (Date.now() - this.heard < STREAM_SILENT_MS) return;
    this.dropStream();
    // Whatever the dead stream missed.
    this.request();
    this.listen();
  }

  private dropStream(): void {
    this.closeStream?.();
    this.closeStream = null;
    if (this.watchdog) clearInterval(this.watchdog);
    this.watchdog = null;
  }
}

/** Window events after which the app may have missed news. */
const WINDOW_WAKES = ['online', 'focus', 'pageshow'] as const;

/** The change stream, with the browser's EventSource. */
const browserStream: StreamOpener = (onCursor, onClosed, onPing) => {
  const es = new EventSource('/api/v2/sync/stream');
  es.addEventListener('ping', onPing);
  es.addEventListener('changes', (ev) => {
    try {
      onCursor(Number((JSON.parse((ev as MessageEvent).data) as { cursor: number }).cursor));
    } catch {
      // Ignore a malformed event; the next one carries the cursor too.
    }
  });
  es.onerror = () => {
    // CONNECTING means the browser is retrying on its own.
    if (es.readyState === EventSource.CLOSED) onClosed();
  };
  return () => es.close();
};

const encoder = new TextEncoder();

/** The next changes to push: at most PUSH_BATCH and about maxBytes, never none. */
function takeBatch(outbox: readonly Change[], maxBytes: number): Change[] {
  const out: Change[] = [];
  let bytes = 0;
  for (const { entity, id, field, value, hlc } of outbox) {
    if (out.length === PUSH_BATCH) break;
    const change = { entity, id, field, value, hlc };
    const size = encoder.encode(JSON.stringify(change)).length + 1;
    if (out.length && bytes + size > maxBytes) break;
    out.push(change);
    bytes += size;
  }
  return out;
}
