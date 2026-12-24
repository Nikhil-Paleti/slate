import { describe, expect, it } from 'vitest';
import { filesIn, pictureText, renderMarkdown as md } from './markdown';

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

  it('reads marks in marks, against words, and as themselves after a \\', () => {
    const text = (s: string) => md(s).slice(3, -4);
    expect(text('**bold *both* bold** _a **b**_')).toBe('<strong>bold <em>both</em> bold</strong> <em>a <strong>b</strong></em>');
    expect(text('***all***')).toBe('<em><strong>all</strong></em>');
    expect(text('un**frigging**real **Note:**this')).toBe('un<strong>frigging</strong>real <strong>Note:</strong>this');
    expect(text('~~a **b**~~ __c__')).toBe('<del>a <strong>b</strong></del> <strong>c</strong>');
    for (const same of ['snake_case_name', '2 * 3 * 4', 'a ~ b ~~ c', '** a **', '*open', 'a**', '[x]', '`open']) expect(text(same)).toBe(same);
    expect(text('\\*not\\* \\[a\\](https:) C:\\dir \\\\')).toBe('*not* [a](https:) C:\\dir \\');
    expect(text('``a`b`` `` ` ``')).toBe('<code>a`b</code> <code>`</code>');
    expect(text('**https://a.b/x_y**')).toContain('<strong><a href="https://a.b/x_y"');
    expect(text('[w](https://a.b/x_(y))')).toContain('href="https://a.b/x_(y)"');
    expect(md('\\- a\n1\\. b\n\\# c')).toBe('<p>- a<br>1. b<br># c</p>');
  });

  it('ends code where as many backticks do', () => {
    expect(md('````md\n```\nx\n```\n````\ny')).toBe('<pre><code class="language-md">```\nx\n```</code></pre><p>y</p>');
    expect(md('```x``` y')).toBe('<p><code>x</code> y</p>');
  });

  it('is quick with a text full of marks', () => {
    for (const s of ['*a ', 'a*', '` `` ', '[', '![a](', 'https://a.b/[']) {
      const start = performance.now();
      md(s.repeat(20000));
      expect(performance.now() - start).toBeLessThan(1500);
    }
  });

  it('draws a rule for three or more dashes, stars or underscores', () => {
    for (const rule of ['---', '***', '_____', '- - -', ' * * * ']) expect(md(`a\n\n${rule}\nb`)).toBe('<p>a</p><hr><p>b</p>');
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

  it('puts lists and other blocks inside a list item', () => {
    expect(md('- a\n  - b\n    1. c\n  - d\n- e')).toBe('<ul><li>a<ul><li>b<ol><li>c</li></ol></li><li>d</li></ul></li><li>e</li></ul>');
    expect(md('1. a\n\t- [x] b\n2. c')).toBe('<ol><li>a<ul><li class="task"><input type="checkbox" disabled checked> b</li></ul></li><li>c</li></ol>');
    expect(md('- a\n  more\n\n  Then\n\n  ```\n    x\n  ```\n- b\n\nAfter')).toBe(
      '<ul><li>a<br>more<p>Then</p><pre><code>  x</code></pre></li><li>b</li></ul><p>After</p>',
    );
  });

  it('keeps a list whole across blank lines, and its first number', () => {
    expect(md('1. a\n\n2. b')).toBe('<ol><li>a</li><li>b</li></ol>');
    expect(md('3. c\n4. d')).toBe('<ol start="3"><li>c</li><li>d</li></ol>');
    expect(md('- a\n\n1. b')).toBe('<ul><li>a</li></ul><ol><li>b</li></ol>');
  });

  it('stops nesting before it gets too deep', () => {
    expect(md('>'.repeat(50000)).length).toBeLessThan(60000 * 5);
    expect(md(Array.from({ length: 300 }, (_, n) => `${' '.repeat(n * 2)}- x`).join('\n'))).toContain('x');
  });

  it('gets past a heading set in from the edge', () => {
    expect(md('  # Goal')).toBe('<h1>Goal</h1>');
    expect(md('- one\n  ## Two')).toBe('<ul><li>one<h2>Two</h2></li></ul>');
    expect(md('    # deep')).toBe('<pre><code># deep</code></pre>');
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

  it('links an address that has no https://, and no file or word', () => {
    const to = (s: string) => [...md(s).matchAll(/href="([^"]*)"[^>]*>([^<]*)/g)].map((m) => `${m[2]} > ${m[1]}`);
    expect(to('[skills](skills.nikhilpaleti.com)')).toEqual(['skills > https://skills.nikhilpaleti.com']);
    expect(to('[a](docs.rs/serde?q=1#x) [b](example.shop) [c](www.a.co:80/)')).toEqual(['a > https://docs.rs/serde?q=1#x', 'b > https://example.shop', 'c > https://www.a.co:80/']);
    expect(to('For github.com/Nikhil-Paleti/agent-skills, (see docs.rs/serde) or notes.com.')).toEqual([
      'github.com/Nikhil-Paleti/agent-skills > https://github.com/Nikhil-Paleti/agent-skills',
      'docs.rs/serde > https://docs.rs/serde',
      'notes.com > https://notes.com',
    ]);
    for (const not of ['main.rs', 'src/main.rs', 'lib.rs/', 'e.g. this', 'Node.js', 'a.b.c', '1.5', 'install.sh', 'x.community', 'me@notes', 'end.In', 'window.open', '`notes.com`', '[a](main.rs)', '[a](README.md)', '[a](docs/a.md)', '[a](#part)', '[a](/x)', '[a](x)', '[a](1.5)'])
      expect(to(not), not).toEqual([]);
  });

  it('names a picture kept in slate, and loads nothing itself', () => {
    expect(md('Look: ![The <gate>](slate-file:0198c1-ab)')).toBe('<p>Look: <img data-file="0198c1-ab" alt="The &lt;gate&gt;"></p>');
    expect(md('![](slate-file:a)')).toBe('<p><img data-file="a" alt=""></p>');
    expect(md('![The `gate` <x>](slate-file:a)')).toBe('<p><img data-file="a" alt="The gate &lt;x&gt;"></p>');
    // A picture that is a link itself.
    expect(md('[![Map](slate-file:a)](https://example.com)')).toBe(
      '<p><a href="https://example.com" target="_blank" rel="noopener noreferrer"><img data-file="a" alt="Map"></a></p>',
    );
    // A picture on another site is a link to it.
    expect(md('![Map](https://example.com/a.png)')).toBe(
      '<p><a href="https://example.com/a.png" target="_blank" rel="noopener noreferrer">Map</a></p>',
    );
    for (const not of ['![x](slate-file:../a)', '![x](slate-file:)', '![x](slate-file:a"b)', '![x](data:image/png,1)', '![x](/api/me)', '[x](slate-file:a)']) {
      expect(md(not)).not.toMatch(/<(img|a)\b/);
    }
    expect(md('![x" onerror="alert(1)](slate-file:a)')).not.toMatch(/"\s*onerror/);
  });

  it('keeps a link or picture out of the address it is glued to', () => {
    const link = '<a href="https://b.c/onclick=x//" target="_blank" rel="noopener noreferrer">y</a>';
    const before = '<a href="https://a.b/" target="_blank" rel="noopener noreferrer">https://a.b/</a>';
    expect(md('https://a.b/[y](https://b.c/onclick=x//)')).toBe(`<p>${before}${link}</p>`);
    expect(md('https://a.b/![y](slate-file:a)')).toBe(`<p>${before}<img data-file="a" alt="y"></p>`);
    expect(md('[z](https://a.b/![y](slate-file:a))')).not.toMatch(/href="[^"]*<img/);
  });

  it('reads what goes on over a line end, letters by name, titles and [words][label]', () => {
    expect(md('**a\nb** `c\nd`\\\ne')).toBe('<p><strong>a<br>b</strong> <code>c d</code><br>e</p>');
    expect(md('&copy; &mdash; &#8364; &x20ac; &amp;lt; AT&T; \\&copy;')).toBe('<p>© — € &amp;x20ac; &amp;lt; AT&amp;T; &amp;copy;</p>');
    expect(md('[a][x] [X] [no]\n\n[x]: notes.com "Notes"')).toBe(
      '<p><a href="https://notes.com" title="Notes" target="_blank" rel="noopener noreferrer">a</a> <a href="https://notes.com" title="Notes" target="_blank" rel="noopener noreferrer">X</a> [no]</p>',
    );
    expect(md('~a~ ~~b~~ ~~~c~~~ ~d~~ ~5 to ~6')).toBe('<p><del>a</del> <del>b</del> ~~~c~~~ ~d~~ ~5 to ~6</p>');
    expect(md('me@a.co, <me@a.co>, https://a.b/w_(x)?y=1&z=2). www.a.co')).toMatch(/mailto:me@a\.co.*mailto:me@a\.co.*"https:\/\/a\.b\/w_\(x\)\?y=1&amp;z=2".*"https:\/\/www\.a\.co"/);
    expect(md('[see https://a.b/x here](https://c.d)')).toContain('>see https://a.b/x here</a>');
    expect(md('<b title="*x*">*y*</b>')).toBe('<p>&lt;b title=&quot;*x*&quot;&gt;<em>y</em>&lt;/b&gt;</p>');
  });

  it('makes a quote that says so a callout', () => {
    expect(md('> [!NOTE]\n> Read *this*\n> - a')).toBe('<blockquote class="callout note"><p class="callout-title">Note</p><p>Read <em>this</em></p><ul><li>a</li></ul></blockquote>');
    expect(md('> [!Warning]  \n>\n> b')).toContain('class="callout warning"');
    for (const not of ['> [!NOTE] same line', '> [!OTHER]\n> x', '> x\n> [!NOTE]', '[!NOTE]\nx']) expect(md(not), not).not.toContain('callout');
  });

  it('names a diagram for what draws it', () => {
    expect(md('```mermaid\npie\n"a<b": 1\n```')).toBe('<pre class="diagram"><code>pie\n&quot;a&lt;b&quot;: 1</code></pre>');
  });

  it('reads footnotes, and [^1] where there is one', () => {
    expect(md('So[^1] it is[^b][^c].\n\n[^1]: Because.\n[^b]: One\n\n    - two\nlazy')).toBe(
      '<p>So<sup>1</sup> it is<sup>b</sup>[^c].</p><div class="footnote" data-n="1"><p>Because.</p></div><div class="footnote" data-n="b"><p>One</p><ul><li>two<br>lazy</li></ul></div>',
    );
    expect(md('Not[^1] here `[^1]`')).toBe('<p>Not[^1] here <code>[^1]</code></p>');
  });

  it('names math for what draws it, and leaves money alone', () => {
    const tex = (s: string) => [...md(s).matchAll(/data-math="(\w+)" data-tex="([^"]*)"/g)].map((m) => `${m[1]} ${m[2]}`);
    expect(tex('So $x^2$, ($a_1*b_2*c$) and $`a*b*`$ or $$y$$ here')).toEqual(['line x^2', 'line a_1*b_2*c', 'line a*b*', 'large y']);
    expect(tex('$$\nx\n- y\n$$\n\n$$z$$\n\n```math\nw\n```\n> $$\n> v\n> $$')).toEqual(['large x\n- y', 'large z', 'large w', 'large v']);
    expect(tex('| $\\|x\\|$ |\n|---|')).toEqual(['line |x|']);
    for (const not of ['costs $5 and $10', '$5-$10', '$20-30 a month, or 5$', '$5 to 10$', '$1,000 for one$', '$HOME/$USER', '\\$x$', '$ x$', '`$x$`', '$$\nopen', 'US$5$']) expect(tex(not), not).toEqual([]);
    expect(md('$$\nopen\n\nnext')).toBe('<p>$$<br>open</p><p>next</p>');
  });

  it('writes a picture and finds the ones in a text', () => {
    expect(pictureText('0198-a', 'Gate [new]\n')).toBe('![Gate  new](slate-file:0198-a)');
    expect(filesIn(`${pictureText('0198-a', 'One')} and ${pictureText('b_2', '')}\n![again](slate-file:0198-a)`)).toEqual(['0198-a', 'b_2']);
    expect(filesIn('slate-file:nope')).toEqual([]);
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
