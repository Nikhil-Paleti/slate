// What a block of code can be written in. The name is what Markdown has after
// the ```, as GitHub knows it. Any other can be typed.

/** Its name, what it's called, and the other names it goes by. */
const KNOWN: [name: string, label: string, also?: string][] = [
  ['', 'Plain text', 'text txt plain plaintext'],
  ['bash', 'Bash', 'sh shell zsh console'],
  ['c', 'C', 'h'],
  ['cpp', 'C++', 'c++ cc cxx hpp'],
  ['csharp', 'C#', 'c# cs'],
  ['css', 'CSS'],
  ['cuda', 'CUDA', 'cu'],
  ['diff', 'Diff', 'patch'],
  ['dockerfile', 'Dockerfile', 'docker'],
  ['go', 'Go', 'golang'],
  ['html', 'HTML'],
  ['java', 'Java'],
  ['javascript', 'JavaScript', 'js jsx'],
  ['json', 'JSON', 'jsonc'],
  ['kotlin', 'Kotlin', 'kt'],
  ['latex', 'LaTeX', 'tex'],
  ['lua', 'Lua'],
  ['makefile', 'Makefile', 'make'],
  ['markdown', 'Markdown', 'md'],
  ['math', 'Math'],
  ['mermaid', 'Mermaid diagram'],
  ['python', 'Python', 'py'],
  ['ruby', 'Ruby', 'rb'],
  ['rust', 'Rust', 'rs'],
  ['sql', 'SQL'],
  ['starlark', 'Starlark', 'bzl bazel'],
  ['svelte', 'Svelte'],
  ['swift', 'Swift'],
  ['toml', 'TOML'],
  ['typescript', 'TypeScript', 'ts tsx'],
  ['vim', 'Vim script', 'viml vimscript'],
  ['xml', 'XML'],
  ['yaml', 'YAML', 'yml'],
  ['zig', 'Zig'],
];

const names = new Map(KNOWN.flatMap(([name, , also]) => [name, ...(also?.split(' ') ?? [])].map((n) => [n, name] as const)));

/** The language in what follows the ```, which can go on after it. */
const nameIn = (info: string): string => /^\S*/.exec(info)![0];

/** Its name in the list below, or the one it has. */
export const languageOf = (info: string): string => names.get(nameIn(info).toLowerCase()) ?? nameIn(info);

/** What there is to choose from, with the one it has. */
export function languages(info: string): { value: string; label: string; keywords: string }[] {
  const list = KNOWN.map(([value, label, also = '']) => ({ value, label, keywords: `${value} ${also}` }));
  const now = languageOf(info);
  return names.has(now) ? list : [...list, { value: now, label: now, keywords: '' }];
}

/** The same with another language. What it says after that stays, unless there's no language for it to follow. */
export function withLanguage(info: string, language: string): string {
  const name = language.trim().replaceAll('`', '').replace(/\s+/g, '-');
  return name && name + info.slice(nameIn(info).length);
}
