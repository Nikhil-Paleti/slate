// @vitest-environment happy-dom
// Writing on a card's page, through the app: what's saved, and when he leaves.
import 'fake-indexeddb/auto';
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import App from '../App.svelte';
import { Api } from '../lib/api';
import { IdbStore } from '../lib/persist';
import { Session } from '../lib/session.svelte';
import { fakePast } from '../lib/test/fake-past';
import { fakeServer } from '../lib/test/fake-server';
import { toastSettled } from '../lib/test/toast';
import { Ui } from '../lib/ui.svelte';

/** A note written every way but the way slate writes one. */
const ODD = 'Plan\n====\n* a\n    * b\n- [X] c\n\n|x|y|\n|-|-|\n|1|2|\n\n\n__bold__  \nend\n\n';

let comp: ReturnType<typeof mount> | null = null;
let copy = 0;

async function setup() {
  history.replaceState(null, '', '/');
  localStorage.clear();
  const name = `slate-writing-${copy++}`;
  const server = fakeServer();
  const net = { on: true };
  const fetch = ((...args: Parameters<typeof server.fetch>) => (net.on ? server.fetch(...args) : Promise.reject(new TypeError('offline')))) as typeof server.fetch;
  /** Slate opened on this device, as after a reload. */
  const open = async () => {
    const session = new Session({ storage: localStorage, store: new IdbStore(name), api: new Api('', fetch), openStream: null, navigate: () => {} });
    await session.open();
    return session;
  };
  const session = await open();
  const r = session.replica;
  r.edit('space', 'house', { name: 'House', state: 'active', position: 'a' });
  r.edit('topic', 'shed', { name: 'Shed', space_id: 'house', status: 'active', position: 'a' });
  r.edit('task', 'n', { title: 'Odd', short_id: '7k3m9x2q', topic_id: 'shed', description: ODD });
  const ui = new Ui(localStorage);
  const target = document.createElement('div');
  document.body.append(target);
  comp = mount(App, { target, props: { session, ui, past: fakePast() } });
  flushSync();
  return { ui, r, open, net };
}

const page = () => document.querySelector<HTMLElement>('.task-page .description [contenteditable="true"]')!;

function press(key: string) {
  document.body.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  flushSync();
}

function write(text: string) {
  const e = new Event('paste', { bubbles: true, cancelable: true });
  Object.assign(e, { clipboardData: { files: [], types: ['text/plain'], getData: (t: string) => (t === 'text/plain' ? text : '') } });
  page().dispatchEvent(e);
  flushSync();
}

/** A click in the text and out of it again. */
function visit() {
  page().focus();
  page().dispatchEvent(new FocusEvent('blur'));
  flushSync();
}

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));

afterEach(async () => {
  await toastSettled();
  if (comp) unmount(comp);
  comp = null;
  document.body.innerHTML = '';
  localStorage.clear();
  history.replaceState(null, '', '/');
});

describe('writing on a card', () => {
  it('changes nothing in a note that was only opened, clicked and left', async () => {
    const { ui, r } = await setup();
    const was = { ...r.tasks.get('n')! };
    ui.show('n');
    flushSync();
    visit();
    await pause(1200);
    press('Escape');
    expect(page()).toBeNull();
    expect(r.tasks.get('n')).toEqual(was);
  });

  it('makes one card of what is written on a new one, however often it saves', async () => {
    const { ui, r } = await setup();
    ui.showTopic('shed');
    flushSync();
    const was = r.tasks.size;
    press('c');
    write('First words');
    await pause(1200);
    write(' and more');
    await pause(1200);
    write(' and the last');
    press('Escape');
    expect(r.tasks.size).toBe(was + 1);
    expect([...r.tasks.values()].at(-1)).toMatchObject({ description: 'First words and more and the last', topic_id: 'shed', deleted: false });
  });

  it('leaves the cursor and the scroll place where they are when it saves', async () => {
    const { ui, r } = await setup();
    ui.showTopic('shed');
    flushSync();
    press('c');
    for (const open of ['new', 'n']) {
      if (open === 'n') {
        press('Escape');
        ui.show('n');
        flushSync();
      }
      // The page has the focus once it has come in.
      await pause(50);
      const section = document.querySelector<HTMLElement>('.task-page')!;
      page().focus();
      expect(document.activeElement).toBe(page());
      write('Some words');
      section.scrollTop = 40;
      const saved = [...r.tasks.values()].map((t) => t.description);
      await pause(1200);
      expect([...r.tasks.values()].map((t) => t.description)).not.toEqual(saved);
      expect(document.activeElement).toBe(page());
      expect(section.scrollTop).toBe(40);
    }
  });

  it('leaves nothing of a new card whose text was clicked and not written in', async () => {
    const { r } = await setup();
    const was = r.tasks.size;
    press('c');
    visit();
    await pause(1200);
    press('Escape');
    expect(page()).toBeNull();
    expect(r.tasks.size).toBe(was);
  });

  it('has the last words on this device after a reload or a closed tab, and after going back', async () => {
    const { ui, open, r, net } = await setup();
    ui.show('n');
    flushSync();
    await pause(200);
    // With no connection, only what reached the device is there.
    net.on = false;
    write('Just now. ');
    window.dispatchEvent(new Event('pagehide'));
    const again = await open();
    expect(again.replica.tasks.get('n')!.description).toBe(ODD.replace('Plan\n', 'Just now. Plan\n'));

    write('Then this. ');
    ui.back();
    flushSync();
    expect(r.tasks.get('n')!.description).toContain('Just now. Then this. Plan');
  });
});
