// @vitest-environment happy-dom
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { loadColors } from '../lib/color-code';
import { drawMath } from '../lib/draw-math';
import { drawDiagram } from '../lib/draw-diagram';
import { filesIn, pictureText } from '../lib/markdown';
import { MemoryFiles, Pictures } from '../lib/pictures.svelte';
import { choose as pick, pick as pickIn } from '../lib/test/pick';
import WritePage from '../lib/test/WritePage.svelte';

const png = (name: string, type = 'image/png') => new File([new Uint8Array(4)], name, { type });

beforeEach(() => void vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] }));
afterEach(() => void vi.useRealTimers());

function setup(text: string, { withPictures = true, pictures: given }: { withPictures?: boolean; pictures?: Pictures } = {}) {
  const api = { send: vi.fn(async (_id: string, _name: string, _blob: Blob) => {}), get: async () => null };
  const pictures = given ?? (withPictures ? new Pictures(new MemoryFiles(), api) : undefined);
  // What the app does: what's saved is what it shows next.
  const props = $state({ of: 'a', text, pictures, placeholder: 'Add a description…', onsave: vi.fn((t: string) => void (props.text = t)) });
  const target = document.createElement('div');
  document.body.append(target);
  const comp = mount(WritePage, { target, props });
  flushSync();
  const page = target.querySelector<HTMLElement>('[contenteditable="true"]')!;
  /** Pastes or drops, as the browser would hand it over. */
  const give = (kind: 'paste' | 'drop', files: File[], data: Record<string, string> = {}) => {
    const e = new Event(kind, { bubbles: true, cancelable: true });
    const items = { files, types: [...Object.keys(data), ...(files.length ? ['Files'] : [])], getData: (t: string) => data[t] ?? '' };
    Object.assign(e, { [kind === 'paste' ? 'clipboardData' : 'dataTransfer']: items });
    page.dispatchEvent(e);
    flushSync();
  };
  const write = (words: string) => give('paste', [], { 'text/plain': words });
  return { api, props, target, page, give, write, done: () => unmount(comp) };
}

describe('writing on the page', () => {
  it('shows the text as it reads, with nothing to press first', () => {
    const { page, props, done } = setup('# Goal\n\nKeep it to **one page**. <script>x</script>\n\n- [ ] one');
    expect(page.querySelector('h1')?.textContent).toBe('Goal');
    expect(page.querySelector('strong')?.textContent).toBe('one page');
    expect(page.querySelector('script')).toBeNull();
    expect(page.getAttribute('aria-label')).toBe('Description');
    done();
    // Looking changes nothing.
    expect(props.onsave).not.toHaveBeenCalled();
  });

  it('draws math, and shows its source while he is in it', async () => {
    // slate's page has a doctype, which happy-dom doesn't know.
    Object.defineProperty(document, 'compatMode', { value: 'CSS1Compat' });
    const { page, props, done } = setup('Area $\\pi r^2$ here\n\n$$\n\\frac{1}{2}\n$$\n\n$$\\nope$$');
    await drawMath(document.createElement('i'), 'x', false);
    await new Promise((r) => setImmediate(r));
    const [line, block, wrong] = [page.querySelector('.drawn')!, ...page.querySelectorAll('.drawn-block')];
    expect(line!.querySelector('annotation')?.textContent).toBe('\\pi r^2');
    expect(page.querySelector('.hidden')?.textContent).toBe('$\\pi r^2$');
    expect(block!.querySelector('.figure .katex-display annotation')?.textContent).toBe('\\frac{1}{2}');
    // What can't be drawn says why, and shows what's there.
    expect(wrong!.classList.contains('wrong')).toBe(true);
    expect(wrong!.querySelector('.error')?.textContent).toMatch(/Undefined control sequence: \\nope/);
    page.dispatchEvent(new FocusEvent('focus'));
    line!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    expect(page.querySelector('.drawn')).toBeNull();
    expect(page.querySelector('.source')?.textContent).toBe('$\\pi r^2$');
    block!.querySelector('.figure')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    expect(block!.classList.contains('open')).toBe(true);
    expect(page.querySelector('.drawn')).not.toBeNull();
    page.dispatchEvent(new FocusEvent('blur'));
    expect(block!.classList.contains('open')).toBe(false);
    done();
    expect(props.onsave).not.toHaveBeenCalled();
  });

  it('draws diagrams as pictures, and says what is wrong with one', async () => {
    const made: Blob[] = [];
    const make = vi.spyOn(URL, 'createObjectURL').mockImplementation((b) => (made.push(b as Blob), 'blob:x'));
    const bad = 'A@{ img: "https://a.b/i.png", label: "<script>x</script>" } --> B\nclick B href "javascript:alert(1)"\nclick A call go()';
    const { page, props, done } = setup(`\`\`\`mermaid\nflowchart LR\nOne --> Two\n\`\`\`\n\n\`\`\`mermaid\nflowchart LR\nA --\n\`\`\`\n\n\`\`\`mermaid\nflowchart LR\n${bad}\n\`\`\`\n\n\`\`\`constructor\nx\n\`\`\``);
    const blocks = [...page.querySelectorAll('.drawn-block')];
    expect(blocks).toHaveLength(3);
    await vi.waitFor(() => expect(blocks[1]!.querySelector('.error')?.textContent).toMatch(/^Error at line 2/), 5000);
    await vi.waitFor(() => expect(page.querySelectorAll('.figure img')).toHaveLength(2), 5000);
    expect(blocks[0]!.querySelector('img')?.alt).toBe('Diagram: One, Two');
    // Its code shows with the error.
    expect(blocks[1]!.classList.contains('wrong')).toBe(true);
    expect(blocks[1]!.querySelector('code')?.textContent).toBe('flowchart LR\nA --');
    for (const svg of await Promise.all(made.map((b) => b.text()))) expect(svg).not.toMatch(/<script|<style|foreignObject|javascript:|var\(|\son\w+=/);
    page.dispatchEvent(new FocusEvent('focus'));
    blocks[0]!.querySelector('.figure')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
    expect(blocks[0]!.classList.contains('open')).toBe(true);
    page.dispatchEvent(new FocusEvent('blur'));
    done();
    expect(props.onsave).not.toHaveBeenCalled();
    make.mockRestore();
  });

  it('draws a diagram again in the new color when the theme changes', async () => {
    const make = vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:x');
    const el = document.body.appendChild(document.createElement('div'));
    expect(await drawDiagram(el, 'flowchart LR\nA --> B')).toBeNull();
    expect(await drawDiagram(el, 'nonsense')).toBe('Mermaid doesn’t know this kind of diagram.');
    expect(el.textContent).toBe('nonsense');
    await drawDiagram(el, 'pie\n"a": 1');
    const before = make.mock.calls.length;
    document.documentElement.dataset.micaAccent = 'green';
    await vi.waitFor(() => expect(make.mock.calls.length).toBeGreaterThan(before), 5000);
    el.remove();
    make.mockRestore();
  });

  it('counts footnotes in the order the text gets to them', () => {
    const { page, props, done } = setup('One[^b][^a], again[^b].\n\n[^a]: Second\n[^b]: First');
    expect([...page.querySelectorAll('sup.drawn')].map((x) => x.textContent)).toEqual(['1', '2', '1']);
    expect([...page.querySelectorAll('.footnote')].map((x) => `${x.getAttribute('data-n')} ${x.textContent}`)).toEqual(['2 Second', '1 First']);
    done();
    expect(props.onsave).not.toHaveBeenCalled();
  });

  it('sizes the arrow over a letter by script, as the security header stops a style in the text', async () => {
    Object.defineProperty(document, 'compatMode', { value: 'CSS1Compat' });
    const set = vi.spyOn(CSSStyleDeclaration.prototype, 'cssText', 'set');
    const el = document.createElement('div');
    expect(await drawMath(el, '\\vec{x}', false)).toBeNull();
    expect(set).toHaveBeenCalledWith(expect.stringMatching(/^width:0\.4/));
    set.mockRestore();
  });

  describe('the language of code', () => {
    const fieldOf = (page: HTMLElement, i = 0) => page.querySelectorAll<HTMLInputElement>('.language input')[i]!;
    const key = (el: Element, k: string, more: KeyboardEventInit = {}) => (el.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...more })), flushSync());
    /** Goes to it from the code, types a name and takes the first one offered. */
    async function choose(page: HTMLElement, name: string, i = 0) {
      const field = fieldOf(page, i);
      field.focus();
      flushSync();
      field.value = name;
      field.dispatchEvent(new InputEvent('input', { bubbles: true }));
      flushSync();
      let first: string | undefined;
      await vi.waitFor(() => {
        const [option] = document.querySelectorAll('.mica-combobox-option');
        expect(option?.hasAttribute('data-highlighted')).toBe(true);
        first = option!.textContent!.trim();
        expect(first).not.toBe('Plain text');
      });
      key(field, 'Enter');
      await tick();
      flushSync();
      return first;
    }
    const saved = (props: { onsave: ReturnType<typeof vi.fn> }) => (vi.advanceTimersByTime(1000), props.onsave.mock.lastCall?.[0]);

    it('shows it, and changes it in place with one undo', async () => {
      const { page, props, done } = setup('One\n\n```python title="a"\nx = 1\n```\n\n```\ny\n```\n\n```brainfuck\n+\n```');
      expect([0, 1, 2].map((i) => fieldOf(page, i).value)).toEqual(['Python', 'Plain text', 'brainfuck']);
      // Its letters aren't the text's.
      expect(page.querySelector('pre code')?.textContent).toBe('x = 1');
      expect(await choose(page, 'cpp')).toBe('C++');
      expect(fieldOf(page).value).toBe('C++');
      expect(document.activeElement).toBe(page);
      expect(saved(props)).toBe('One\n\n```cpp title="a"\nx = 1\n```\n\n```\ny\n```\n\n```brainfuck\n+\n```');
      key(page, 'z', { ctrlKey: true });
      expect(fieldOf(page).value).toBe('Python');
      expect(saved(props)).toContain('```python title="a"');
      done();
    });

    it('changes with the mouse', async () => {
      const { page, props, done } = setup('```python\nx\n```');
      fieldOf(page).focus();
      flushSync();
      pick([...document.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent!.trim() === 'Go')!);
      await tick();
      expect(saved(props)).toBe('```go\nx\n```');
      done();
    });

    it('goes along when the block is copied', () => {
      const text = 'One\n\n```python title="a"\nx = 1\n```\n\n$$\nx\n$$\n\n$$y$$';
      const { page, props, give, done } = setup(text);
      const copied: Record<string, string> = {};
      page.focus();
      key(page, 'a', { ctrlKey: true });
      page.dispatchEvent(Object.assign(new Event('cut', { bubbles: true, cancelable: true }), { clipboardData: { clearData: () => {}, setData: (type: string, data: string) => void (copied[type] = data) } }));
      flushSync();
      expect(saved(props)).toBe('');
      give('paste', [], copied);
      expect(saved(props)).toBe(text);
      expect(fieldOf(page).value).toBe('Python');
      done();
    });

    it('takes any name', async () => {
      const { page, props, done } = setup('```python\nx\n```');
      expect(await choose(page, 'My `lang')).toBe('Use “My `lang”');
      expect(saved(props)).toBe('```My-lang\nx\n```');
      expect(fieldOf(page).value).toBe('My-lang');
      done();
    });

    it('goes from code to drawn and back', async () => {
      const { page, props, done } = setup('```python\nx^2\n```');
      page.dispatchEvent(new FocusEvent('focus'));
      await choose(page, 'math');
      const block = page.querySelector('.drawn-block')!;
      // He's in it, so it shows what he writes.
      expect(block.classList.contains('open')).toBe(true);
      expect(saved(props)).toBe('```math\nx^2\n```');
      page.dispatchEvent(new FocusEvent('blur'));
      expect(block.classList.contains('open')).toBe(false);
      page.dispatchEvent(new FocusEvent('focus'));
      await choose(page, 'rust');
      expect(page.querySelector('.drawn-block')).toBeNull();
      expect(saved(props)).toBe('```rust\nx^2\n```');
      done();
    });

    it('stays open while he picks, and takes the dollars off math', async () => {
      const { page, props, done } = setup('$$\nx\n$$');
      page.dispatchEvent(new FocusEvent('focus'));
      page.querySelector('.figure')!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
      const block = page.querySelector('.drawn-block')!;
      page.dispatchEvent(new FocusEvent('blur', { relatedTarget: fieldOf(page) }));
      expect(block.classList.contains('open')).toBe(true);
      await choose(page, 'sql');
      expect(saved(props)).toBe('```sql\nx\n```');
      done();
    });

    it('is reached with Shift+Tab, and left with Tab or Escape', async () => {
      const { page, done } = setup('```python\nx\n```');
      page.focus();
      page.dispatchEvent(new FocusEvent('focus'));
      for (const back of ['Tab', 'Escape']) {
        key(page, 'Tab', { shiftKey: true });
        expect(document.activeElement).toBe(fieldOf(page));
        key(fieldOf(page), back);
        await tick();
        flushSync();
        await vi.waitFor(() => expect(document.activeElement).toBe(page));
      }
      expect(fieldOf(page).value).toBe('Python');
      done();
    });
  });

  describe('the kind of a callout', () => {
    const kindOf = (page: HTMLElement, i = 0) => page.querySelectorAll<HTMLElement>('.callout-title button')[i]!;
    const key = (el: Element, k: string, more: KeyboardEventInit = {}) => (el.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...more })), flushSync());
    const saved = (props: { onsave: ReturnType<typeof vi.fn> }) => (vi.advanceTimersByTime(1000), props.onsave.mock.lastCall?.[0]);

    it('changes in place with the mouse, with one undo', async () => {
      const { page, props, done } = setup('> [!NOTE]\n> One\n\n> [!TIP]\n> Two\n\n> Three');
      expect([0, 1].map((i) => kindOf(page, i).textContent!.trim())).toEqual(['Note', 'Tip']);
      expect(page.querySelectorAll('blockquote')).toHaveLength(3);
      pickIn(kindOf(page), 'Warning');
      await tick();
      expect(page.querySelector('blockquote')!.className).toBe('callout warning');
      expect(kindOf(page).textContent!.trim()).toBe('Warning');
      expect(document.activeElement).toBe(page);
      expect(saved(props)).toBe('> [!WARNING]\n> One\n\n> [!TIP]\n> Two\n\n> Three');
      key(page, 'z', { ctrlKey: true });
      expect(page.querySelector('blockquote')!.className).toBe('callout note');
      expect(saved(props)).toBe('> [!NOTE]\n> One\n\n> [!TIP]\n> Two\n\n> Three');
      done();
    });

    it('is reached with Shift+Tab, picked with the keys, and left with Escape', async () => {
      const { page, props, done } = setup('> [!NOTE]\n> One');
      page.focus();
      key(page, 'Tab', { shiftKey: true });
      expect(document.activeElement).toBe(kindOf(page));
      expect(kindOf(page).getAttribute('aria-expanded')).toBe('true');
      key(kindOf(page), 'Escape');
      await tick();
      expect(document.activeElement).toBe(page);
      key(page, 'Tab', { shiftKey: true });
      await vi.waitFor(() => expect(document.querySelector('[role="option"][data-highlighted]')?.textContent?.trim()).toBe('Note'));
      key(kindOf(page), 'ArrowDown');
      key(kindOf(page), 'Enter');
      await tick();
      expect(saved(props)).toBe('> [!TIP]\n> One');
      expect(document.activeElement).toBe(page);
      done();
    });
  });

  it('says what goes there while it is empty', () => {
    const { page, write, done } = setup('');
    expect(page.querySelector('.hint')?.getAttribute('data-hint')).toBe('Add a description…');
    write('x');
    expect(page.querySelector('.hint')).toBeNull();
    done();
  });

  it('saves a moment after he stops, when he leaves, and when it goes away', () => {
    const { page, props, write, done } = setup('');
    write('one');
    vi.advanceTimersByTime(900);
    expect(props.onsave).not.toHaveBeenCalled();
    vi.advanceTimersByTime(200);
    expect(props.onsave).toHaveBeenLastCalledWith('one', 'a');
    flushSync();
    write(' two');
    page.dispatchEvent(new FocusEvent('blur'));
    expect(props.onsave).toHaveBeenLastCalledWith('one two', 'a');
    flushSync();
    write(' three');
    done();
    expect(props.onsave).toHaveBeenLastCalledWith('one two three', 'a');
    expect(props.onsave).toHaveBeenCalledTimes(3);
  });

  it('saves now and then while he goes on without a stop', () => {
    const { props, write, done } = setup('');
    for (let n = 0; n < 24; n++) {
      write('x');
      vi.advanceTimersByTime(500);
    }
    expect(props.onsave).toHaveBeenCalledTimes(1);
    done();
  });

  it('ticks a box, changing only that one', () => {
    const src = 'Before\n- [ ] one\n    - [ ] two\n* [x] three';
    const { page, props, done } = setup(src);
    const boxes = () => [...page.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')];
    expect(boxes().map((b) => b.getAttribute('aria-label'))).toEqual(['one', 'two', 'three']);
    boxes()[1]!.click();
    vi.advanceTimersByTime(1100);
    expect(props.onsave).toHaveBeenLastCalledWith(src.replace('[ ] two', '[x] two'), 'a');
    flushSync();
    boxes()[2]!.click();
    vi.advanceTimersByTime(1100);
    expect(props.onsave).toHaveBeenLastCalledWith(src.replace('[ ] two', '[x] two').replace('[x] three', '[ ] three'), 'a');
    done();
  });

  it('takes in an edit from elsewhere and keeps what he is typing', () => {
    const { page, props, write, done } = setup('First.');
    write('Mine. ');
    props.text = 'First.\n\nBy an agent.';
    flushSync();
    expect(page.textContent).toBe('Mine. First.By an agent.');
    expect(props.onsave).toHaveBeenLastCalledWith('Mine. First.\n\nBy an agent.', 'a');
    flushSync();
    // With nothing of his in it, it's just shown.
    vi.advanceTimersByTime(10 * 60 * 1000);
    props.onsave.mockClear();
    props.text = 'All new.';
    flushSync();
    expect(page.textContent).toBe('All new.');
    vi.advanceTimersByTime(5000);
    expect(props.onsave).not.toHaveBeenCalled();
    done();
  });

  it('pastes Markdown as what it says, and an address over words as a link', () => {
    const { page, give, write, done } = setup('');
    write('## Plan\n\n- a\n- b');
    expect(page.querySelector('h2')?.textContent).toBe('Plan');
    expect(page.querySelectorAll('li')).toHaveLength(2);
    // From a code editor it comes with colors that say nothing.
    give('paste', [], { 'text/plain': '\n\n# Big', 'text/html': '<div style="color:red"><span># Big</span></div>' });
    expect(page.querySelector('h1')?.textContent).toBe('Big');
    done();
  });
});

describe('pictures on the page', () => {
  it('go in where they are pasted, and are sent once saved', async () => {
    const { api, props, page, give, done } = setup('Before after');
    give('paste', [png('image.png')]);
    const id = page.querySelector<HTMLImageElement>('img[data-file]')!.dataset.file!;
    expect(api.send).not.toHaveBeenCalled();
    page.dispatchEvent(new FocusEvent('blur'));
    expect(filesIn(props.text)).toEqual([id]);
    expect(props.text).toContain('![Picture](slate-file:');
    vi.useRealTimers();
    await vi.waitFor(() => expect(api.send).toHaveBeenCalledTimes(1));
    expect(api.send.mock.calls[0]![0]).toBe(id);
    done();
  });

  it('go in several at once, named after their files', () => {
    const { page, give, done } = setup('');
    give('paste', [png('garden-gate_old.png'), png('IMG 2.jpeg', 'image/jpeg')]);
    expect([...page.querySelectorAll<HTMLImageElement>('img[data-file]')].map((i) => i.alt)).toEqual(['garden gate old', 'IMG 2']);
    done();
  });

  it('say why one is not taken, and leave the text alone', () => {
    const { target, page, give, done } = setup('Text');
    give('paste', [png('a.svg', 'image/svg+xml')]);
    expect(page.textContent).toBe('Text');
    expect(target.querySelector('[role="alert"]')?.textContent).toContain('slate takes PNG');
    done();
  });

  it('are not taken when text comes with them', () => {
    const { page, give, done } = setup('');
    give('paste', [png('image.png')], { 'text/plain': 'words' });
    expect(page.textContent).toBe('words');
    expect(page.querySelector<HTMLImageElement>('img[data-file]')).toBeNull();
    done();
  });

  it('come from the file window too', () => {
    const { target, page, done } = setup('Text');
    const input = target.querySelector<HTMLInputElement>('input[type="file"]')!;
    Object.defineProperty(input, 'files', { value: [png('gate.png')] });
    input.dispatchEvent(new Event('change', { bubbles: true }));
    flushSync();
    expect(page.querySelector<HTMLImageElement>('img[data-file]')?.alt).toBe('gate');
    done();
  });

  it('have no button where there are none to be had', () => {
    const { target, done } = setup('Text', { withPictures: false });
    expect(target.querySelector('button, input')).toBeNull();
    done();
  });

  it('show once they are here, and say why until then', async () => {
    vi.useRealTimers();
    let has: Blob | null = null;
    const api = { send: async () => {}, get: vi.fn(async () => has) };
    const pictures = new Pictures(new MemoryFiles(), api);
    const { page, done } = setup(pictureText('x', 'The gate'), { pictures });
    const img = page.querySelector<HTMLImageElement>('img[data-file]')!;
    expect(img.alt).toBe('The gate');
    await vi.waitFor(() => expect(img.alt).toBe("The gate (hasn't reached slate yet)"));
    has = png('gate.png');
    pictures.lookAgain();
    await vi.waitFor(() => expect(img.src).toMatch(/^blob:/));
    expect(img.alt).toBe('The gate');
    done();
  });

  it('say when they are not sent yet', async () => {
    vi.useRealTimers();
    const store = new MemoryFiles();
    const api = { send: async () => {}, get: async () => null };
    const added = new Pictures(store, api);
    const id = added.add(png('gate.png'));
    await added.saved(pictureText(id, ''));
    const { page, done } = setup(pictureText(id, ''), { pictures: new Pictures(store, api) });
    await vi.waitFor(() => expect(page.querySelector<HTMLImageElement>('img[data-file]')!.title).toBe('Not sent to slate yet'));
    done();
  });

  describe('the colors of code', () => {
    const colored = (page: HTMLElement) => [...page.querySelectorAll('[class^="code-"]')].map((el) => `${el.className.slice(5)} ${el.textContent}`);
    const rest = async () => (vi.advanceTimersByTime(200), await loadColors(), await tick());

    it('show, and are not in the text', async () => {
      const { page, props, done } = setup('```python\nreturn 1\n```\n\nreturn 1');
      await rest();
      expect(colored(page)).toEqual(['keyword return', 'number 1']);
      vi.advanceTimersByTime(5000);
      expect(props.onsave).not.toHaveBeenCalled();
      done();
    });

    it('follow the text and the language as they change', async () => {
      const { page, props, write, done } = setup('```python\nreturn\n```');
      await rest();
      page.focus();
      write('None ');
      expect(colored(page)).toEqual(['number None', 'keyword return']);
      props.text = '```cpp\nreturn None\n```';
      flushSync();
      expect(colored(page)).toEqual(['keyword return']);
      props.text = '```\nreturn None\n```';
      flushSync();
      expect(colored(page)).toEqual([]);
      done();
    });

    it('wait for a pause in long code', async () => {
      const { page, props, done } = setup('```python\nreturn\n```');
      await rest();
      props.text = `\`\`\`python\n${'return 1\n'.repeat(2000)}\`\`\``;
      flushSync();
      expect(colored(page).length).toBeLessThan(2);
      await rest();
      expect(colored(page)).toHaveLength(4000);
      done();
    });
  });
});
