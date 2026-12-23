// Pictures in descriptions, on this device. One he adds is kept here first
// and sent when it can be, so it works with no connection. One from the
// server is fetched once and kept, so what he has seen shows offline too.
// All of it goes with the rest of the device's copy when he signs out.

import { SvelteMap } from 'svelte/reactivity';
import { HttpError, SignedOut } from './api';
import type { FileApi } from './file-api';
import { filesIn } from './markdown';
import { uuidv7 } from './replica.svelte';

/** What the server takes; it looks at the bytes, this only at what the browser says. */
export const PICTURE_TYPES = ['image/png', 'image/jpeg', 'image/gif', 'image/webp', 'image/avif'];
export const NOT_A_PICTURE = 'slate takes PNG, JPEG, GIF, WebP and AVIF pictures.';

export interface KeptFile {
  id: string;
  blob: Blob;
  name: string;
  /**
   * draft: added, but no saved text shows it yet. waiting: to be sent.
   * sent: the server has it. refused: the server won't take it (`why`), so
   * it is only here.
   */
  state: 'draft' | 'waiting' | 'sent' | 'refused';
  why?: string;
  /** When it was last shown here, Unix ms. */
  seen_at: number;
}

/** Where the device keeps them. */
export interface FileStore {
  allFiles(): Promise<KeptFile[]>;
  putFile(file: KeptFile): Promise<void>;
  dropFile(id: string): Promise<void>;
}

/** Keeps them only while the page is open: online-only mode, and tests. */
export class MemoryFiles implements FileStore {
  files = new Map<string, KeptFile>();
  allFiles = async () => [...this.files.values()];
  putFile = async (f: KeptFile) => void this.files.set(f.id, { ...f });
  dropFile = async (id: string) => void this.files.delete(id);
}

/** A picture as the page shows it. */
export type Shown =
  | { state: 'here'; url: string; note?: string }
  /** The server has none under this id, so far: another device may still have to send it. */
  | { state: 'missing' }
  /** Not here, and the server can't be reached. */
  | { state: 'away' };

/** A draft this old isn't in an editor any more. */
const DRAFT_MS = 24 * 60 * 60 * 1000;

const QUOTA = 'QuotaExceededError';
const full = (e: unknown): boolean => e instanceof DOMException && e.name === QUOTA;

export class Pictures {
  /** What's known of each picture asked for; none yet while it loads. */
  readonly shown = new SvelteMap<string, Shown>();
  /** How many wait to be sent: signing out would lose them. */
  waiting = $state(0);
  /** Once what the device holds is read. */
  readonly ready: Promise<void>;
  private kept = new Map<string, KeptFile>();
  private asked = new Set<string>();
  private sending: Promise<void> | null = null;
  /** Pictures on their way into the store. */
  private adding = new Set<Promise<void>>();

  constructor(
    private store: FileStore,
    private api: FileApi,
    /** Something he should know, like a picture the server won't take. */
    private problem: (message: string) => void = () => {},
    /** The largest he lets in, in MB, or null for no limit. */
    private maxMb: () => number | null = () => null,
  ) {
    this.ready = this.load();
  }

  private async load(): Promise<void> {
    try {
      for (const f of await this.store.allFiles()) {
        if (f.state === 'draft' && f.seen_at < Date.now() - DRAFT_MS) await this.store.dropFile(f.id);
        else if (!this.kept.has(f.id)) this.kept.set(f.id, f);
      }
    } catch (e) {
      console.warn('slate: reading the pictures on this device failed', e);
    }
    this.count();
  }

  private count(): void {
    this.waiting = [...this.kept.values()].filter((f) => f.state === 'waiting').length;
  }

  /** Lets go of all but what the server doesn't have yet. */
  async keepWaiting(): Promise<void> {
    await this.ready;
    for (const f of this.kept.values()) if (f.state !== 'waiting') await this.store.dropFile(f.id).catch(() => {});
  }

  /**
   * Takes a picture he pasted, dropped or picked, and returns its id at once
   * for the text; keeping it goes on behind. It's sent once a saved text
   * shows it. Throws an Error that says why when it isn't one slate takes.
   */
  add(file: Blob & { name?: string }): string {
    const maxMb = this.maxMb();
    if (!PICTURE_TYPES.includes(file.type)) throw new Error(NOT_A_PICTURE);
    if (maxMb !== null && file.size > maxMb * 1024 * 1024) throw new Error(`That picture is over ${maxMb} MB, the most you set in Settings.`);
    const kept: KeptFile = { id: uuidv7(), blob: file, name: file.name ?? '', state: 'draft', seen_at: Date.now() };
    this.show(kept);
    const keeping = this.ready
      .then(() => this.put(kept))
      .catch((e: unknown) => {
        console.warn('slate: keeping a picture failed', e);
        // Still sent while this page is open, just not kept for later.
        this.kept.set(kept.id, kept);
        this.problem(`${full(e) ? "There's no room left on this device for that picture." : "Couldn't save that picture on this device."} Keep slate open until it's sent.`);
      })
      .finally(() => this.adding.delete(keeping));
    this.adding.add(keeping);
    return kept.id;
  }

  /** A text was saved: the drafts it shows are now to be sent. Returns whether there are any. */
  async saved(text: string): Promise<boolean> {
    const ids = filesIn(text);
    await Promise.all([this.ready, ...this.adding]);
    const now = ids.map((id) => this.kept.get(id)).filter((f) => f?.state === 'draft');
    for (const f of now) await this.mark({ ...f!, state: 'waiting' });
    return now.length > 0;
  }

  /**
   * Sends what waits, one at a time. A picture the server won't take is kept
   * here and he's told. Without a connection the rest go on waiting; signed
   * out, it throws SignedOut.
   */
  send(): Promise<void> {
    this.sending ??= this.sendAll().finally(() => (this.sending = null));
    return this.sending;
  }

  private async sendAll(): Promise<void> {
    await this.ready;
    for (;;) {
      const next = [...this.kept.values()].find((f) => f.state === 'waiting');
      if (!next) return;
      try {
        await this.api.send(next.id, next.name, next.blob);
      } catch (e) {
        if (e instanceof SignedOut) throw e;
        // Only these are about the picture itself. Anything else may pass later.
        if (!(e instanceof HttpError) || ![413, 415, 422].includes(e.status)) return;
        await this.mark({ ...next, state: 'refused', why: e.message });
        this.show(this.kept.get(next.id)!);
        this.problem(`A picture couldn't be saved to slate, so only this device has it. ${e.message}`);
        continue;
      }
      await this.mark({ ...next, state: 'sent' });
      this.show(this.kept.get(next.id)!);
    }
  }

  /** Asks for a picture; `shown` has it once it's known. Call it from an effect, not while drawing. */
  want(id: string): void {
    if (this.asked.has(id)) return;
    this.asked.add(id);
    void this.find(id);
  }

  /** The server may have more now: looks again for the ones that weren't there. */
  lookAgain(): void {
    for (const [id, s] of this.shown) if (s.state !== 'here') void this.find(id);
  }

  private async find(id: string): Promise<void> {
    await this.ready;
    const kept = this.kept.get(id);
    if (kept) {
      this.show(kept);
      this.put({ ...kept, seen_at: Date.now() }).catch(() => {});
      return;
    }
    let blob: Blob | null;
    try {
      blob = await this.api.get(id);
    } catch {
      if (this.shown.get(id)?.state !== 'here') this.shown.set(id, { state: 'away' });
      return;
    }
    if (!blob) {
      if (this.shown.get(id)?.state !== 'here') this.shown.set(id, { state: 'missing' });
      return;
    }
    const file: KeptFile = { id, blob, name: '', state: 'sent', seen_at: Date.now() };
    this.show(file);
    // Shown either way; keeping it is only for next time.
    await this.put(file).catch((e: unknown) => {
      if (!full(e)) console.warn('slate: keeping a picture on this device failed', e);
    });
  }

  private show(f: KeptFile): void {
    const was = this.shown.get(f.id);
    const url = was?.state === 'here' ? was.url : URL.createObjectURL(f.blob);
    const note = f.state === 'refused' ? `Only on this device: ${f.why}` : f.state === 'waiting' ? 'Not sent to slate yet' : undefined;
    this.shown.set(f.id, { state: 'here', url, ...(note ? { note } : {}) });
  }

  /** A new state for a picture here. It counts for this page even if saving it fails. */
  private async mark(f: KeptFile): Promise<void> {
    this.kept.set(f.id, f);
    this.count();
    await this.put(f).catch((e: unknown) => console.warn('slate: saving a picture\'s state failed', e));
  }

  /** Keeps it, making room by dropping what the server also has, seen longest ago first. */
  private async put(f: KeptFile): Promise<void> {
    for (;;) {
      try {
        await this.store.putFile(f);
        this.kept.set(f.id, f);
        return;
      } catch (e) {
        const oldest = full(e)
          ? [...this.kept.values()].filter((k) => k.state === 'sent' && k.id !== f.id).sort((a, b) => a.seen_at - b.seen_at)[0]
          : undefined;
        if (!oldest) throw e;
        await this.store.dropFile(oldest.id);
        this.kept.delete(oldest.id);
      }
    }
  }
}
