<script lang="ts">
  // What kind of callout it is, as its title. It reads as text until it's pressed.
  import { Select } from 'mica';
  import { CALLOUTS } from '../lib/markdown';
  import type { FieldProps } from '../lib/write/field.svelte';

  let { value, onpick, onclose }: FieldProps = $props();

  const options = Object.entries(CALLOUTS).map(([value, label]) => ({ value, label }));
</script>

<Select quiet size="sm" label="Kind of callout" title="Change the kind (Shift+Tab)" {options} {value} onchange={onpick} onopenchange={(open) => !open && onclose()} />
