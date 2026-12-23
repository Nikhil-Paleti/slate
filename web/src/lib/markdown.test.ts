import { describe, expect, it } from 'vitest';
import { renderMarkdown as md } from './markdown';

describe('renderMarkdown', () => {
  it('renders the common pieces', () => {
    expect(md('# Goal\nFind the **batch** size, see `results/sweep.csv`.')).toBe(
      '<h1>Goal</h1><p>Find the <strong>batch</strong> size, see <code>results/sweep.csv</code>.</p>',
    );
    expect(md('## Plan\n### Steps')).toBe('<h2>Plan</h2><h3>Steps</h3>');
    expect(md('#### Notes\n##### More\ntext\n###### Least')).toBe('<h4>Notes</h4><h5>More</h5><p>text</p><h6>Least</h6>');
    expect(md('####### seven')).toBe('<p>####### seven</p>');
    expect(md('- one\n- [x] two\n- [ ] *three*')).toBe(
      '<ul><li>one</li><li class="task"><input type="checkbox" disabled checked> two</li>' +
        '<li class="task"><input type="checkbox" disabled> <em>three</em></li></ul>',
    );
    expect(md('1. a\n2. b')).toBe('<ol><li>a</li><li>b</li></ol>');
    expect(md('> quoted')).toBe('<blockquote><p>quoted</p></blockquote>');
    expect(md('```\n<b>x</b>\n```')).toBe('<pre><code>&lt;b&gt;x&lt;/b&gt;</code></pre>');
    expect(md('line one\nline two')).toBe('<p>line one<br>line two</p>');
  });

  it('draws a rule for three or more dashes, stars or underscores', () => {
    for (const rule of ['---', '***', '_____', '- - -', ' * * * ']) expect(md(`a\n${rule}\nb`)).toBe('<p>a</p><hr><p>b</p>');
    expect(md('- one\n- - -\n- two')).toBe('<ul><li>one</li></ul><hr><ul><li>two</li></ul>');
    for (const not of ['--', '-*-', '--- x']) expect(md(not)).not.toContain('<hr>');
  });

  it('lays out a table', () => {
    expect(md('| Wood | Cost |\n|---|--:|\n| Oak | **40** |\n| Pine |')).toBe(
      '<table><thead><tr><th>Wood</th><th align="right">Cost</th></tr></thead>' +
        '<tbody><tr><td>Oak</td><td align="right"><strong>40</strong></td></tr><tr><td>Pine</td><td align="right"></td></tr></tbody></table>',
    );
    // The outer bars can go, \| is a bar in the text, and extra cells are dropped.
    expect(md('Sizes\na | b\n:-: | -\n`x \\| y` | 2 | 3\n\nAfter')).toBe(
      '<p>Sizes</p><table><thead><tr><th align="center">a</th><th>b</th></tr></thead>' +
        '<tbody><tr><td align="center"><code>x | y</code></td><td>2</td></tr></tbody></table><p>After</p>',
    );
    expect(md('| a |\n|---|\n- one')).toBe('<table><thead><tr><th>a</th></tr></thead></table><ul><li>one</li></ul>');
    for (const not of ['a | b\nc | d', 'a | b\n---', '| a | b |\n|---|', '| a |']) expect(md(not)).not.toContain('<table');
  });

  it('gets past a heading set in from the edge', () => {
    expect(md('  # Goal')).toBe('<h1>Goal</h1>');
    expect(md('- one\n  ## Two')).toBe('<ul><li>one</li></ul><h2>Two</h2>');
    expect(md('    # deep')).toBe('<p>    # deep</p>');
  });

  it('links http, https and mailto only', () => {
    expect(md('[docs](https://example.com/a?b=1)')).toBe(
      '<p><a href="https://example.com/a?b=1" target="_blank" rel="noopener noreferrer">docs</a></p>',
    );
    expect(md('see https://example.com.')).toBe(
      '<p>see <a href="https://example.com" target="_blank" rel="noopener noreferrer">https://example.com</a>.</p>',
    );
    // Code right after a link stays out of its address.
    expect(md('https://example.com/`a`')).toContain('href="https://example.com/" target="_blank" rel="noopener noreferrer">https://example.com/</a><code>a</code>');
    expect(md('\u00001\u0000')).toBe('<p>1</p>');
    expect(md('[x](javascript:alert(1))')).not.toContain('<a');
    expect(md('[x](data:text/html,hi)')).not.toContain('<a');
  });

  it('never lets markup through', () => {
    const evil = [
      '<script>alert(1)</script>',
      '<img src=x onerror=alert(1)>',
      '[a](https://x.com" onmouseover="alert(1))',
      '**<i>**',
      '`</code><script>`',
      '[<img src=x>](https://x.com)',
      '| <img src=x onerror=alert(1)> |\n|:-:|\n| <script>alert(1)</script> |',
    ];
    for (const e of evil) {
      const html = md(e);
      expect(html).not.toMatch(/<(script|img|i)\b/);
      expect(html).not.toMatch(/<[a-z]+[^>]*\son\w+=/);
      expect(html).not.toMatch(/href="[^"]*&quot/);
    }
  });
});
