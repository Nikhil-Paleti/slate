// @vitest-environment happy-dom
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import About from './About.svelte';

/** happy-dom lays nothing out: this says how tall the text is, folded and whole. */
function tall(whole: number, shown: number) {
  vi.spyOn(HTMLElement.prototype, 'scrollHeight', 'get').mockReturnValue(whole);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(shown);
}

function about(props: { text: string }) {
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(About, { target, props: { of: 'home', name: 'Home', onsave: () => {}, ...props } });
  flushSync();
  const button = (words: string) => [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === words);
  const section = target.querySelector('.about')!;
  return { section, button, done: () => (unmount(comp), target.remove()) };
}

afterEach(() => vi.restoreAllMocks());

describe('a description under a name', () => {
  it('folds a long one, and Show more opens it', () => {
    tall(400, 120);
    const { section, button, done } = about({ text: 'Long' });
    expect(section.className).toContain('folded');
    button('Show more')!.click();
    flushSync();
    expect(section.className).not.toContain('folded');
    button('Show less')!.click();
    flushSync();
    expect(section.className).toContain('folded');
    done();
  });

  it('has no Show more when all of it shows, or there is none', () => {
    tall(80, 80);
    for (const text of ['Short', '']) {
      const { button, done } = about({ text });
      expect(button('Show more')).toBeUndefined();
      done();
    }
  });
});
