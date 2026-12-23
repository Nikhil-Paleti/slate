// A small stand-in for the slate server, behind a fake `fetch`, so the
// sync code runs against real HTTP shapes: per-field newest clock wins,
// a change log with seqs, pull pages.

import type { AgentChanges } from '../api';
import type { Review } from '../look-back';
import type { Change, LoggedChange } from '../types';
import schema from './schema.json';

export interface FakeServer {
  fetch: typeof fetch;
  /** Changes the server has, as an agent or another device would add them. */
  add(c: Change, author?: string, agent?: string): void;
  log: LoggedChange[];
  /** Answer every request with this status instead (401, 302, 503...). */
  status: number | null;
  /** Refuse a pushed change with this message. */
  reject: ((c: Change) => string | null) | null;
  pageSize: number;
  /** Refuse push bodies longer than this with a 413. */
  maxBody: number | null;
  /** The server's clock; answers carry it, and pushes more than a day past it are refused. */
  now: number | null;
  requests: string[];
  /** The API has moved on: every path of this app answers 426, as the ones from before do. */
  newer: boolean;
  /** What `/api/config` gives as the sign-out page. */
  signOutUrl: string | null;
  /** Old short ids of tasks that have another now, to their ids. */
  formerIds: Map<string, string>;
  /** What the server keeps of agents' changes, by task id; none, as an older server, answers 404. */
  agentChanges: Map<string, AgentChanges>;
  /** What a review answers, given what was asked. */
  review: ((asked: URLSearchParams) => Review) | null;
  /** How many changes each accepted push carried. */
  pushes: number[];
  /**
   * Goes back to a backup taken at `seq`, then jumps the seq ahead as the
   * server does when it starts again.
   */
  restoreTo(seq: number): void;
}

/** Every synced field by kind of row, as the server writes them. */
const SCHEMA: Record<string, Record<string, unknown>> = schema;

/** What the server says to an app older than its API. */
export const UPDATED = 'slate was updated. Reload this tab; what you did here is kept.';

export function fakeServer(): FakeServer {
  const winning = new Map<string, LoggedChange>();
  let seq = 0;
  const gaps: [number, number][] = [];
  const server: FakeServer = {
    log: [],
    status: null,
    reject: null,
    pageSize: 1000,
    maxBody: null,
    now: null,
    requests: [],
    newer: false,
    signOutUrl: 'https://login.example.test/logout',
    formerIds: new Map(),
    agentChanges: new Map(),
    review: null,
    pushes: [],
    add(c, author = 'Nikhil', agent) {
      const key = `${c.entity}/${c.id}/${c.field}`;
      const cur = winning.get(key);
      if (cur && cur.hlc >= c.hlc) return;
      const logged: LoggedChange = { ...c, seq: ++seq, author, ...(agent ? { agent } : {}) };
      winning.set(key, logged);
      server.log.push(logged);
    },
    restoreTo(at) {
      server.log = server.log.filter((c) => c.seq <= at);
      winning.clear();
      for (const c of server.log) winning.set(`${c.entity}/${c.id}/${c.field}`, c);
      gaps.push([at, at + 1000]);
      seq = at + 1000;
    },
    fetch: (async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = new URL(String(input), 'http://slate.test');
      server.requests.push(`${init?.method ?? 'GET'} ${url.pathname}`);
      if (server.status !== null) return new Response('{}', { status: server.status });
      if (url.pathname === '/api/config') {
        return Response.json({ sign_out_url: server.signOutUrl });
      }
      // The paths from before, which an app that wasn't reloaded still asks for.
      if (server.newer || !url.pathname.startsWith('/api/v2/')) {
        return Response.json({ error: { code: 'old_client', message: UPDATED } }, { status: 426 });
      }
      const task = /^\/api\/v2\/tasks\/([^/]+)$/.exec(url.pathname);
      if (task) {
        const id = server.formerIds.get(decodeURIComponent(task[1] ?? '').toUpperCase());
        if (id) return Response.json({ id });
      }
      const agents = /^\/api\/v2\/tasks\/([^/]+)\/agent-changes$/.exec(url.pathname);
      const list = agents && server.agentChanges.get(decodeURIComponent(agents[1] ?? ''));
      if (list) return Response.json(list);
      if (url.pathname === '/api/v2/review' && server.review) {
        return Response.json(server.review(url.searchParams));
      }
      if (url.pathname === '/api/v2/sync/push') {
        if (server.maxBody !== null && String(init?.body).length > server.maxBody) {
          return Response.json({ error: { message: 'too big' } }, { status: 413 });
        }
        const body = JSON.parse(String(init?.body)) as { client_id: string; changes: Change[] };
        server.pushes.push(body.changes.length);
        const results = body.changes.map((c) => {
          // As the server does: a change's clock must be the pusher's.
          if (!c.hlc.endsWith(`-${body.client_id}`)) {
            return { result: 'rejected', code: 'bad_hlc', message: "hlc node must be the pushing client's id" };
          }
          if (server.now !== null && Number(c.hlc.slice(0, 16)) > server.now + 5 * 60 * 1000) {
            return { result: 'rejected', code: 'clock_skew', message: "this device's clock is more than 5 minutes ahead" };
          }
          if (!SCHEMA[c.entity]) return { result: 'rejected', code: 'unknown_entity', message: `no entity ${c.entity}` };
          if (!(c.field in SCHEMA[c.entity]!)) return { result: 'rejected', code: 'unknown_field', message: `no ${c.field} on ${c.entity}` };
          const why = server.reject?.(c);
          if (why) return { result: 'rejected', code: 'invalid_value', message: why };
          const key = `${c.entity}/${c.id}/${c.field}`;
          const cur = winning.get(key);
          if (cur && cur.hlc >= c.hlc) return { result: 'stale' };
          server.add(c);
          return { result: 'accepted' };
        });
        return Response.json({ results, ...(server.now !== null ? { now: server.now } : {}) });
      }
      if (url.pathname === '/api/v2/sync/pull') {
        const since = Number(url.searchParams.get('since'));
        if (since > seq || gaps.some(([after, upto]) => after < since && since < upto)) {
          const error = { code: 'cursor_unknown', message: "the server's data was restored or replaced; pull again from 0" };
          return Response.json({ error }, { status: 409 });
        }
        const all = [...winning.values()].filter((c) => c.seq > since).sort((a, b) => a.seq - b.seq);
        const changes = all.slice(0, server.pageSize);
        return Response.json({
          changes,
          cursor: all.length > changes.length ? changes.at(-1)!.seq : Math.max(seq, since),
          more: all.length > changes.length,
          ...(server.now !== null ? { now: server.now } : {}),
        });
      }
      return Response.json({ error: { message: 'not found' } }, { status: 404 });
    }) as typeof fetch,
  };
  return server;
}

/** A clock text for tests: ms, counter, node. */
export function hlc(ms: number, node = 'other', counter = 0): string {
  return `${String(ms).padStart(16, '0')}-${String(counter).padStart(5, '0')}-${node}`;
}
