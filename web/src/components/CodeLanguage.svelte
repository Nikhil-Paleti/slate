<script lang="ts">
  // The language a block of code is in, at its top. It reads as text until
  // it's pressed. Then it's a list to pick from, or to type any other name in.
  import { Combobox } from 'mica';
  import { languageOf, languages } from '../lib/languages';

  let {
    info,
    onpick,
    onclose,
  }: {
    /** What follows the ``` in Markdown. */
    info: string;
    onpick: (language: string) => void;
    onclose: () => void;
  } = $props();
</script>

<Combobox
  quiet
  size="sm"
  label="Language"
  title="Change the language (Shift+Tab)"
  options={languages(info)}
  value={languageOf(info)}
  labels={{ create: (name) => `Use “${name}”` }}
  onchange={onpick}
  oncreate={onpick}
  onopenchange={(open) => !open && onclose()}
/>
