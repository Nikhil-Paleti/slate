<script lang="ts">
  // Picks an icon by name, as the Color select above it picks a color: a row
  // of a dozen buttons is wider than a dialog or a panel.
  import { Icon, Select } from 'mica';
  import type { ComponentProps } from 'svelte';
  import '../lib/glyphs';

  let {
    icons,
    value = $bindable(''),
    none,
    letter,
    onchange,
    id,
  }: {
    /** Names from mica's set. */
    icons: readonly string[];
    /** The icon picked, or '' for none. */
    value?: string;
    /** What having none shows instead, "First letter"; leave out where it always has one. */
    none?: string;
    /** The letter drawn where there's no icon. */
    letter?: string;
    onchange?: (icon: string) => void;
    id?: string;
  } = $props();

  // One picked elsewhere, past these, still shows.
  const all = $derived(value && !icons.includes(value) ? [...icons, value] : icons);
  const options = $derived([
    ...(none ? [{ value: '', label: none }] : []),
    ...all.map((i) => ({ value: i, label: i[0]!.toUpperCase() + i.slice(1) })),
  ]);
</script>

<Select {id} label="Icon" showLabel {options} bind:value {onchange}>
  {#snippet icon(option: { value: string })}
    {#if option.value}<Icon name={option.value as ComponentProps<typeof Icon>['name']} size="md" />{:else}<span class="letter" aria-hidden="true">{letter || 'A'}</span>{/if}
  {/snippet}
</Select>

<style>
  .letter {
    width: var(--mica-icon-md);
    text-align: center;
  }
</style>
