// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { filesIn } from '../lib/markdown';
import { MemoryFiles, Pictures } from '../lib/pictures.svelte';
import EditMarkdown from '../lib/test/EditMarkdown.svelte';

const png = (name: string, type = 'image/png') => new File([new Uint8Array(4)], name, { type });

function setup(text: string, { withPictures = true, maxMb = null as number | null } = {}) {
  const api = { send: vi.fn(async (_id: string, _name: string, _blob: Blob) => {}), get: async () => null };
  const pictures = withPictures ? new Pictures(new MemoryFiles(), api, () => {}, () => maxMb) : undefined;
  const onsave = vi.fn();
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(EditMarkdown, { target, props: { text, pictures, onsave } });
  flushSync();
  const box = target.querySelector('textarea')!;
  box.focus();
  /** Pastes or drops, as the browser would hand it over. */
  const give = (kind: 'paste' | 'drop', files: File[], types = ['Files']) => {
    const e = new Event(kind, { bubbles: true, cancelable: true });
    Object.assign(e, { [kind === 'paste' ? 'clipboardData' : 'dataTransfer']: { files, types } });
    box.dispatchEvent(e);
    flushSync();
    return e.defaultPrevented;
  };
  return { api, onsave, target, box, give, done: () => unmount(comp) };
}

describe('writing a description', () => {
  it('puts a pasted picture where the cursor is, and sends it once saved', async () => {
    const { api, onsave, box, give, done } = setup('Before after');
    box.setSelectionRange(7, 7);
    expect(give('paste', [png('image.png')])).toBe(true);
    const [id] = filesIn(box.value);
    expect(box.value).toBe(`Before ![Picture](slate-file:${id})after`);
    expect(box.selectionStart).toBe(box.value.length - 'after'.length);
    expect(api.send).not.toHaveBeenCalled();
    box.dispatchEvent(new FocusEvent('blur'));
    expect(onsave).toHaveBeenCalledExactlyOnceWith(box.value);
    await vi.waitFor(() => expect(api.send).toHaveBeenCalledTimes(1));
    expect(api.send.mock.calls[0]![0]).toBe(id);
    done();
  });

  it('takes several at once, named after their files', () => {
    const { box, give, done } = setup('');
    give('drop', [png('garden-gate_old.png'), png('IMG 2.jpeg', 'image/jpeg')]);
    expect(box.value).toMatch(/^!\[garden gate old\]\(slate-file:[\w-]+\)!\[IMG 2\]\(slate-file:[\w-]+\)$/);
    done();
  });

  it('says why it will not take a file, and leaves the text alone', () => {
    const { target, box, give, done } = setup('Text');
    give('drop', [png('a.svg', 'image/svg+xml')]);
    expect(box.value).toBe('Text');
    expect(target.textContent).toContain('slate takes PNG');
    done();
  });

  it('leaves pasted text to the browser, a picture of it along or not', () => {
    const { box, give, done } = setup('');
    expect(give('paste', [])).toBe(false);
    expect(give('paste', [png('image.png')], ['text/plain', 'Files'])).toBe(false);
    expect(box.value).toBe('');
    done();
  });

  it('stays open while he picks a file', async () => {
    const { onsave, target, box, done } = setup('Text');
    const input = target.querySelector<HTMLInputElement>('input[type="file"]')!;
    input.click = () => {};
    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Add picture')!.click();
    box.dispatchEvent(new FocusEvent('blur'));
    expect(onsave).not.toHaveBeenCalled();
    Object.defineProperty(input, 'files', { value: [png('gate.png')] });
    input.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(box.value).toContain('![gate](slate-file:');
    box.dispatchEvent(new FocusEvent('blur'));
    expect(onsave).toHaveBeenCalledTimes(1);
    done();
  });

  it('is a plain box where there are no pictures', () => {
    const { onsave, target, box, give, done } = setup('Text', { withPictures: false });
    expect(target.querySelector('button, input')).toBeNull();
    expect(give('paste', [png('image.png')])).toBe(false);
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', metaKey: true, bubbles: true }));
    box.dispatchEvent(new FocusEvent('blur'));
    expect(onsave).toHaveBeenCalledExactlyOnceWith('Text');
    done();
  });
});
