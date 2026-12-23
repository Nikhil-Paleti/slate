<script lang="ts">
  // A setting that is a whole number or not set, as a row: it saves when the
  // field loses focus or on Enter, and Clear unsets it.
  import { Button, ListRow, TextField } from 'mica';
  import { untrack } from 'svelte';
  import { wholeNumber } from '../lib/settings';

  let {
    title,
    label,
    unit,
    max,
    value,
    about,
    onsave,
  }: {
    title: string;
    /** The field's name for a screen reader. */
    label: string;
    /** What it counts, like "days". */
    unit: string;
    max: number;
    value: number | null;
    /** What it does now, set or not. */
    about: string;
    onsave: (value: number | null) => void;
  } = $props();

  let typed = $state(untrack(() => String(value ?? '')));
  let bad = $state(false);

  function save() {
    const n = wholeNumber(typed, max);
    bad = n === undefined;
    if (n === undefined) return;
    onsave(n);
    typed = String(n ?? '');
  }
</script>

<ListRow>
  {title}
  {#snippet description()}
    {#if bad}
      <span role="alert">Use a whole number of {unit} from 1 to {max}.</span>
    {:else}
      {about}
    {/if}
  {/snippet}
  {#snippet end()}
    <TextField
      size="sm"
      {label}
      hideLabel
      inputmode="numeric"
      class="number"
      bind:value={typed}
      invalid={bad}
      onblur={save}
      onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && save()}
    >
      {#snippet end()}{unit}{/snippet}
    </TextField>
    {#if value}
      <Button variant="ghost" size="sm" onclick={() => ((typed = ''), save())}>Clear</Button>
    {/if}
  {/snippet}
</ListRow>
