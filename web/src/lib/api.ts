// Talking to the slate server. Every request goes through the login proxy in
// front of slate; when it no longer knows this browser (signed out, session
// ended or revoked) the answer is a 401 or a redirect to its sign-in page,
// and the app treats both as signed out.

import type { Asked, Review } from './look-back';
import type { Change, LoggedChange } from './types';

export class SignedOut extends Error {
  constructor() {
    super('signed out');
  }
}

export class HttpError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}

export type PushResult =
  | { result: 'accepted' }
  | { result: 'stale' }
  | { result: 'rejected'; code: string; message: string };

export interface PullPage {
  changes: LoggedChange[];
  cursor: number;
  more: boolean;
  /** The server's clock, Unix ms. */
  now?: number;
}

/** What agents changed on a task, as the server keeps it. */
export interface AgentChanges {
  /** When the server began keeping them, Unix ms. */
  since: number;
  /** Newest first. */
  changes: {
    id: number;
    /** `made` when the agent made the task. */
    field: string;
    old: unknown;
    value: unknown;
    agent: string;
    hlc: string;
    at: number;
    /** Null while it stands. */
    settled: 'undone' | 'changed' | null;
  }[];
}

export class Api {
  constructor(
    private base = '',
    private fetcher: typeof fetch = (...args) => fetch(...args),
  ) {}

  private async json<T>(path: string, init: RequestInit = {}): Promise<T> {
    const headers: Record<string, string> = { accept: 'application/json' };
    if (init.body) headers['content-type'] = 'application/json';
    const res = await this.fetcher(this.base + path, {
      ...init,
      headers,
      credentials: 'same-origin',
      // A redirect means the login service wants a sign-in; don't follow it here.
      redirect: 'manual',
      cache: 'no-store',
    });
    if (res.type === 'opaqueredirect' || res.status === 401 || (res.status >= 300 && res.status < 400)) {
      throw new SignedOut();
    }
    if (!res.ok) {
      let message = `slate answered ${res.status}`;
      try {
        const body = (await res.json()) as { error?: { message?: string } };
        message = body.error?.message ?? message;
      } catch {
        // Not JSON; keep the status.
      }
      throw new HttpError(res.status, message);
    }
    // A Wi-Fi sign-in page or a misrouted proxy answers 200 with a web
    // page. Say so, rather than passing for offline with no word.
    if (!res.headers.get('content-type')?.includes('application/json')) {
      throw new HttpError(res.status, "the answer was a web page, not slate's data");
    }
    return (await res.json()) as T;
  }

  /** What the server says about itself: for now, where Sign out goes. */
  config(): Promise<{ sign_out_url: string | null }> {
    return this.json('/api/config');
  }

  /**
   * The id of the task a short id names, as the server knows it, or null.
   * The server also finds a task by every older id it had, which this
   * device doesn't keep.
   */
  async taskId(key: string): Promise<string | null> {
    try {
      const t = await this.json<{ id?: unknown }>(`/api/v2/tasks/${encodeURIComponent(key)}`);
      return typeof t.id === 'string' ? t.id : null;
    } catch (e) {
      if (e instanceof HttpError && e.status === 404) return null;
      throw e;
    }
  }

  agentChanges(taskId: string): Promise<AgentChanges> {
    return this.json(`/api/v2/tasks/${encodeURIComponent(taskId)}/agent-changes`);
  }

  /** What was done in those days, beside the ones before. */
  review({ from, to, before }: Asked): Promise<Review> {
    return this.json(`/api/v2/review?from=${from}&to=${to}&before=${before}`);
  }

  push(clientId: string, changes: Change[]): Promise<{ results: PushResult[]; now?: number }> {
    return this.json('/api/v2/sync/push', {
      method: 'POST',
      body: JSON.stringify({ client_id: clientId, changes }),
    });
  }

  pull(since: number): Promise<PullPage> {
    return this.json(`/api/v2/sync/pull?since=${since}`);
  }
}
