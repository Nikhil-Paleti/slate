// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { pictureText } from '../lib/markdown';
import { MemoryFiles, Pictures } from '../lib/pictures.svelte';
import ShowMarkdown from '../lib/test/ShowMarkdown.svelte';

const png = () => new File([new Uint8Array(4)], 'gate.png', { type: 'image/png' });

async function show(text: string, pictures?: Pictures) {
  const target = document.createElement('div');
  document.body.append(target);
  const props = $state({ text, pictures });
  const comp = mount(ShowMarkdown, { target, props });
  flushSync();
  const img = () => target.querySelector('img')!;
  return { props, img, target, done: () => unmount(comp) };
}

describe('pictures in Markdown', () => {
  it('shows one once it is here, and says why until then', async () => {
    let has: Blob | null = null;
    const api = { send: async () => {}, get: vi.fn(async () => has) };
    const pictures = new Pictures(new MemoryFiles(), api);
    const { img, props, done } = await show(pictureText('x', 'The gate'), pictures);
    expect(img().alt).toBe('The gate');
    expect(img().hasAttribute('src')).toBe(false);
    await vi.waitFor(() => expect(img().alt).toBe("The gate (hasn't reached slate yet)"));
    has = png();
    pictures.lookAgain();
    await vi.waitFor(() => expect(img().src).toMatch(/^blob:/));
    expect(img().alt).toBe('The gate');

    // Drawn anew after an edit, and fetched no more.
    const calls = api.get.mock.calls.length;
    props.text = `New words. ${props.text}`;
    flushSync();
    expect(img().src).toMatch(/^blob:/);
    expect(api.get).toHaveBeenCalledTimes(calls);
    done();
  });

  it('says when one is not sent yet', async () => {
    const pictures = new Pictures(new MemoryFiles(), { send: async () => {}, get: async () => null });
    const id = await pictures.add(png());
    await pictures.saved(pictureText(id, ''));
    const { img, done } = await show(pictureText(id, ''), new Pictures(pictures['store'], pictures['api']));
    await vi.waitFor(() => expect(img().title).toBe('Not sent to slate yet'));
    done();
  });

  it('shows the words where there are no pictures to be had', async () => {
    const { img, done } = await show(pictureText('x', 'The gate'));
    expect(img().alt).toBe('The gate');
    done();
  });
});
