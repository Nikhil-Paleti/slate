// Opens slate on this device: picks where the copy lives, loads it, starts
// sync. Also handles signing out, which always wipes the device's copy first.

import { Api, type AgentChanges } from './api';
import { forgetOffline } from './offline';
import { IdbStore, MemoryStore, DB_NAME, type Store } from './persist';
import { fileApi, type FileApi } from './file-api';
import type { Asked, Review } from './look-back';
import { MemoryFiles, Pictures, type FileStore } from './pictures.svelte';
import { Replica } from './replica.svelte';
import { settingsOf } from './settings';
import { Sync, type StreamOpener } from './sync.svelte';
import { deleteDB } from 'idb';

const CLIENT_KEY = 'slate.client';
/** The last sign-out page the server named, so Sign out works offline too. */
const SIGN_OUT_KEY = 'slate.signOutUrl';
const ONLINE_ONLY_KEY = 'slate.onlineOnly';

/** Shown while another tab on an older version holds the device copy. */
export const WAITING_FOR_OLD_TAB =
  'slate is updating, and another tab still has the old version open. Close or reload that tab, and this one will open.';
/** Shown in a tab that let go of the device copy for a newer one. */
export const LET_GO =
  'slate was updated or changed in another tab. Reload this tab to keep going; what you did here is saved.';
/** Shown when the device copy is newer than this app. */
export const NEWER_COPY = 'A newer slate is open on this device. Reload to get it.';
/** Shown when the device copy won't open for another reason. */
export const OPEN_FAILED = "slate couldn't open its copy on this device. Reload to try again.";

export interface SessionDeps {
  storage?: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;
  api?: Api;
  store?: Store;
  /** Where pictures are kept, and how they reach the server. */
  files?: FileStore;
  fileApi?: FileApi;
  openStream?: StreamOpener | null;
  /** What happens after the copy is wiped: reload, or go to the sign-out page. */
  navigate?: (url: string | null) => void;
}

export class Session {
  readonly replica: Replica;
  readonly sync: Sync;
  readonly pictures: Pictures;
  /** Messages for the person, newest last. */
  problems = $state<string[]>([]);
  /** True once the device copy is loaded; screens can render. */
  loaded = $state(false);
  /**
   * Why this tab can't go on without a reload (the device copy wouldn't
   * open, another tab took it over, or the server was updated), or null.
   */
  reload = $state<string | null>(null);
  /**
   * The login service's sign-out page, as the server names it
   * (`SLATE_SIGN_OUT_URL`). Null when it names none: slate can't sign
   * anyone out itself, so the app then shows no Sign out.
   */
  signOutUrl = $state<string | null>(null);

  private storage: NonNullable<SessionDeps['storage']>;
  private navigate: NonNullable<SessionDeps['navigate']>;
  private api: Api;
  /** Set while this tab itself wipes the copy, so letting go isn't news. */
  private leaving = false;

  constructor(deps: SessionDeps = {}) {
    this.storage = deps.storage ?? localStorage;
    this.navigate = deps.navigate ?? browserNavigate;
    this.api = deps.api ?? new Api();
    this.signOutUrl = this.storage.getItem(SIGN_OUT_KEY);
    const store = deps.store ?? (onlineOnly(this.storage) ? new MemoryStore(false) : new IdbStore());
    this.replica = new Replica(store, clientId(this.storage));
    this.pictures = new Pictures(deps.files ?? (store instanceof IdbStore ? store : new MemoryFiles()), deps.fileApi ?? fileApi(), (m) => this.say(m), () => settingsOf(this.replica).file_max_mb ?? null);
    this.sync = new Sync(
      this.replica,
      this.api,
      {
        signedOut: () => void this.signedOut(),
        problem: (m) => {
          this.problems = [...this.problems.slice(-4), m];
        },
        synced: () => {
          void this.sendPictures();
          this.pictures.lookAgain();
        },
        outdated: (m) => (this.reload = m),
      },
      deps.openStream,
    );
    if (store instanceof IdbStore) {
      store.events = {
        blocked: () => this.say(WAITING_FOR_OLD_TAB),
        beforeClose: () => this.replica.flush(),
        replaced: () => {
          this.sync.stop();
          if (this.leaving) return;
          this.sync.connection = 'stopped';
          this.reload = LET_GO;
        },
      };
    }
    this.replica.onWriteError = () => {
      this.problems = [
        ...this.problems.slice(-4),
        "Couldn't save to this device's storage. Keep slate open until your changes sync.",
      ];
    };
  }

  private say(message: string): void {
    if (!this.problems.includes(message)) this.problems = [...this.problems.slice(-4), message];
  }

  /**
   * Loads the device copy, then syncs. Resolves once the copy is on screen,
   * or with `reload` set if it can't be opened. Never throws.
   */
  async open(): Promise<void> {
    try {
      this.replica.load(await this.replica.store.load());
    } catch (e) {
      // Won't open (a newer version holds it, say), or opened but holds
      // something this app can't read: either way the tab stops here
      // rather than spin on Loading.
      console.error('slate: opening the device copy failed', e);
      this.reload = e instanceof DOMException && e.name === 'VersionError' ? NEWER_COPY : OPEN_FAILED;
      this.sync.connection = 'stopped';
      return;
    } finally {
      this.problems = this.problems.filter((p) => p !== WAITING_FOR_OLD_TAB);
    }
    this.loaded = true;
    await Promise.all([this.sync.start(), this.loadConfig()]);
  }

  /** Asks the server where Sign out goes. Offline, it keeps what it last heard. */
  private async loadConfig(): Promise<void> {
    let url: unknown;
    try {
      url = (await this.api.config()).sign_out_url;
    } catch {
      return;
    }
    this.signOutUrl = typeof url === 'string' && url ? url : null;
    if (this.signOutUrl) this.storage.setItem(SIGN_OUT_KEY, this.signOutUrl);
    else this.storage.removeItem(SIGN_OUT_KEY);
  }

  /**
   * The task a short id names, asking the server when no task here has it,
   * as for an older id it had. Null when
   * neither knows it, or the server can't be reached.
   */
  async findTask(key: string): Promise<string | null> {
    const id = await this.api.taskId(key).catch(() => null);
    const t = id ? this.replica.tasks.get(id) : undefined;
    return t && !t.deleted ? t.id : null;
  }

  /** The server's list of what agents changed on a task; null offline, or from a server that keeps none. */
  agentChanges(taskId: string): Promise<AgentChanges | null> {
    return this.api.agentChanges(taskId).catch(() => null);
  }

  /** A look back over some days, worked out by the server; it can't be had offline. */
  review(days: Asked): Promise<Review> {
    return this.api.review(days);
  }

  get onlineOnly(): boolean {
    return onlineOnly(this.storage);
  }

  /**
   * Online-only keeps nothing on the device; the app pulls everything on
   * each open. Switching reloads so the right store is used. Turning it on
   * sends what's waiting first, and returns false, changing nothing, if
   * any change still hasn't synced: wiping then would lose it.
   */
  async setOnlineOnly(on: boolean): Promise<boolean> {
    if (on === this.onlineOnly) return true;
    if (on) {
      await this.sendWaiting();
      if (this.unsynced) return false;
      await this.replica.flush();
      this.storage.setItem(ONLINE_ONLY_KEY, '1');
      this.leaving = true;
      await Promise.resolve()
        .then(() => deleteDB(DB_NAME))
        .catch(() => {});
      await forgetOffline().catch(() => {});
    } else {
      this.storage.removeItem(ONLINE_ONLY_KEY);
    }
    this.navigate(null);
    return true;
  }

  /** Changes and pictures made here that the server hasn't taken yet. */
  get unsynced(): number {
    return this.replica.outbox.length + this.pictures.waiting;
  }

  /** Never throws: if it's signed out, the next sync finds that out too, and says so. */
  private sendPictures(): Promise<void> {
    return this.pictures.send().catch(() => {});
  }

  /**
   * Sends what's waiting if it can, wipes this device's copy, then goes to
   * the login service's sign-out page (or reloads, if the server named none).
   */
  async signOut(): Promise<void> {
    await this.sendWaiting();
    return this.wipe(this.signOutUrl);
  }

  /** Pushes what's waiting while online. */
  private async sendWaiting(): Promise<void> {
    // A cycle already running returns at once, so try for up to two seconds.
    for (let k = 0; k < 20 && this.unsynced && this.sync.connection === 'online'; k++) {
      await this.sync.cycle();
      if (this.unsynced) await new Promise((r) => setTimeout(r, 100));
    }
    // A picture is slower than an edit: it gets up to ten seconds more.
    if (this.pictures.waiting && this.sync.connection === 'online') {
      await Promise.race([this.sendPictures(), new Promise((r) => setTimeout(r, 10_000))]);
    }
  }

  /**
   * The login service stopped knowing this browser (session ended or revoked). Wipes
   * the copy, but keeps changes that haven't synced, and the device id
   * they're stamped with, so they go up once it lets the browser in again.
   */
  private async signedOut(): Promise<void> {
    await this.pictures.ready;
    if (!this.unsynced) return this.wipe(null);
    this.sync.stop();
    await this.replica.flush();
    await this.replica.store.clearRows().catch(() => {});
    await this.pictures.keepWaiting();
    await forgetOffline().catch(() => {});
    this.navigate(null);
  }

  /**
   * Removes everything slate keeps on this device. Used on sign-out and
   * when the login service stops knowing the browser (session ended or
   * revoked); reloading then lands on its sign-in.
   */
  private async wipe(url: string | null): Promise<void> {
    this.sync.stop();
    await this.replica.store.wipe().catch(() => {});
    await forgetOffline().catch(() => {});
    this.storage.removeItem(CLIENT_KEY);
    this.navigate(url);
  }
}

function onlineOnly(storage: Pick<Storage, 'getItem'>): boolean {
  return storage.getItem(ONLINE_ONLY_KEY) === '1';
}

/**
 * This tab's name in the change log: the browser's lasting `web-` and eight
 * letters, then four for this tab. Tabs share the device copy, so each needs
 * its own clock: two tabs stamping the same clock text would have one
 * edit thrown away as stale.
 */
function clientId(storage: Pick<Storage, 'getItem' | 'setItem'>): string {
  let device = storage.getItem(CLIENT_KEY);
  if (!device || !/^web-[a-z0-9]{8}$/.test(device)) {
    device = 'web-' + randomLetters(8);
    storage.setItem(CLIENT_KEY, device);
  }
  return `${device}-${randomLetters(4)}`;
}

function randomLetters(n: number): string {
  const letters = 'abcdefghijklmnopqrstuvwxyz0123456789';
  return [...crypto.getRandomValues(new Uint8Array(n))].map((b) => letters[b % 36]).join('');
}

function browserNavigate(url: string | null): void {
  if (url) location.assign(url);
  else location.reload();
}
