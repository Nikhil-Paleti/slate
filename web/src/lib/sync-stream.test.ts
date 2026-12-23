// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Api } from './api';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { STREAM_SILENT_MS, Sync, type StreamOpener } from './sync.svelte';
import { fakeServer } from './test/fake-server';

function setup() {
  const server = fakeServer();
  const replica = new Replica(new MemoryStore(), 'web-test0001');
  const streams: { ping: () => void; closed: boolean }[] = [];
  const opener: StreamOpener = (_onCursor, _onClosed, onPing) => {
    const s = { ping: onPing, closed: false };
    streams.push(s);
    return () => void (s.closed = true);
  };
  const sync = new Sync(replica, new Api('', server.fetch), { signedOut: () => {}, problem: () => {}, outdated: () => {} }, opener);
  replica.onLocalEdit = null;
  return { server, sync, streams };
}

describe('Sync change stream', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('keeps a stream that pings, and opens a new one when it goes quiet', async () => {
    const { server, sync, streams } = setup();
    await sync.start();
    expect(streams).toHaveLength(1);

    // Pings every 20 s keep it.
    for (let i = 0; i < 6; i++) {
      await vi.advanceTimersByTimeAsync(20_000);
      streams[0]!.ping();
    }
    expect(streams).toHaveLength(1);

    // Then nothing: the dead one closes, a new one opens, and a cycle
    // picks up what the dead one missed.
    const pulls = server.requests.length;
    await vi.advanceTimersByTimeAsync(STREAM_SILENT_MS + 15_000);
    expect(streams).toHaveLength(2);
    expect(streams[0]!.closed).toBe(true);
    expect(streams[1]!.closed).toBe(false);
    expect(server.requests.length).toBeGreaterThan(pulls);
    sync.stop();
    expect(streams[1]!.closed).toBe(true);
  });

  it('checks the stream and syncs on focus and pageshow', async () => {
    const { server, sync, streams } = setup();
    await sync.start();
    const before = server.requests.length;
    window.dispatchEvent(new Event('focus'));
    await vi.advanceTimersByTimeAsync(0);
    expect(server.requests.length).toBeGreaterThan(before);
    expect(streams).toHaveLength(1);

    // Back from sleep: the clock jumped and no timer ran yet.
    vi.setSystemTime(Date.now() + STREAM_SILENT_MS + 1000);
    window.dispatchEvent(new Event('pageshow'));
    expect(streams).toHaveLength(2);
    expect(streams[0]!.closed).toBe(true);
    sync.stop();
  });
});
