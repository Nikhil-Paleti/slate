<script lang="ts">
  // A setting that's a whole number he types, or nothing: it saves when the
  // field loses focus or on Enter, and says so when the number won't do.
  import { Button, ListRow, TextField } from 'mica';
  import { untrack } from 'svelte';
  import { wholeOf } from '../lib/settings';

  let {
    title,
    description: words,
    label,
    unit,
    max,
    value,
    onset,
  }: {
    title: string;
    description: string;
    /** The field's name, for screen readers. */
    label: string;
    /** After the number: "days". */
    unit: string;
    /** The most the server takes. */
    max: number;
    value: number | null;
    onset: (value: number | null) => void;
  } = $props();

  let text = $state(untrack(() => String(value ?? '')));
  let bad = $state(false);

  function save() {
    const n = wholeOf(text, max);
    bad = n === undefined;
    if (n === undefined) return;
    onset(n);
    text = String(n ?? '');
  }
</script>

<ListRow>
  {title}
  {#snippet description()}
    {#if bad}<span role="alert">Use a whole number from 1 to {max}.</span>{:else}{words}{/if}
  {/snippet}
  {#snippet end()}
    <TextField
      size="sm"
      {label}
      hideLabel
      inputmode="numeric"
      class="number"
      bind:value={text}
      invalid={bad}
      onblur={save}
      onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && save()}
    >
      {#snippet end()}{unit}{/snippet}
    </TextField>
    {#if value}
      <Button variant="ghost" size="sm" onclick={() => ((text = ''), save())}>Clear</Button>
    {/if}
  {/snippet}
</ListRow>
