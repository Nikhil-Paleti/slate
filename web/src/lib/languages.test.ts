import { describe, expect, it } from 'vitest';
import { languageOf, languages, withLanguage } from './languages';

describe('the language of code', () => {
  it('knows one by any of its names', () => {
    expect(['py', 'C++', 'txt', '', 'Rust title="a"', 'brainfuck'].map(languageOf)).toEqual(['python', 'cpp', '', '', 'rust', 'brainfuck']);
    expect(languages('py')).toHaveLength(languages('').length);
    expect(languages('brainfuck').at(-1)).toMatchObject({ value: 'brainfuck', label: 'brainfuck' });
  });

  it('puts another one in its place', () => {
    expect(withLanguage('python title="a"', 'cpp')).toBe('cpp title="a"');
    // With no language, the first word after it would be one.
    expect(withLanguage('python title="a"', '')).toBe('');
    expect(withLanguage('', ' visual `basic ')).toBe('visual-basic');
  });
});
