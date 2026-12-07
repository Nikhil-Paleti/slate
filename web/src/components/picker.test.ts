// @vitest-environment happy-dom
import { createRawSnippet, flushSync, mount, tick, unmount } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import Picker from './Picker.svelte';

async function setup() {
  const picked: number[] = [];
  const onclose = vi.fn();
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(Picker<number>, {
    target,
    props: {
      title: 'Priority',
      options: [
        { value: 1, label: 'Urgent' },
        { value: 2, label: 'High' },
        { value: 3, label: 'Medium' },
      ],
      current: 2,
      onpick: (v: number) => picked.push(v),
      onclose,
      icon: createRawSnippet((v: () => number) => ({ render: () => `<i>${v()}</i>` })),
    },
  });
  flushSync();
  await tick();
  await tick();
  const focused = () => document.activeElement?.textContent?.trim();
  const press = (key: string) => {
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    flushSync();
  };
  return { target, comp, picked, onclose, focused, press };
}

describe('picker', () => {
  it('starts on the current value and moves with the arrows and J/K', async () => {
    const { target, comp, focused, press } = await setup();
    expect(document.querySelector('[role="dialog"]')?.textContent).toContain('Priority');
    expect(focused()).toBe('High');
    press('ArrowDown');
    await tick();
    expect(focused()).toBe('Medium');
    press('k');
    press('k');
    await tick();
    expect(focused()).toBe('Urgent');
    // The value it opened on stays marked current while the keyboard moves.
    expect(document.querySelector('[aria-current="true"]')?.textContent?.trim()).toBe('High');
    unmount(comp);
  });

  it('picks with Enter or the option number', async () => {
    const first = await setup();
    first.press('j');
    first.press('Enter');
    expect(first.picked).toEqual([3]);
    unmount(first.comp);

    const second = await setup();
    second.press('1');
    expect(second.picked).toEqual([1]);
    await vi.waitFor(() => expect(second.onclose).toHaveBeenCalledTimes(1));
    unmount(second.comp);
  });

  it('closes on Escape without picking', async () => {
    const { comp, picked, onclose, press } = await setup();
    press('Escape');
    await vi.waitFor(() => expect(onclose).toHaveBeenCalledTimes(1));
    expect(picked).toEqual([]);
    unmount(comp);
  });

  it('picks with a click', async () => {
    const { target, comp, picked } = await setup();
    [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Urgent')!.click();
    flushSync();
    expect(picked).toEqual([1]);
    unmount(comp);
  });
});
