<script lang="ts">
  // The color of an area or a topic, in its edit dialog: the whole app is in
  // it while that page is open. With none it's in the theme from Settings.
  import { AccentPicker, Button } from 'mica';
  import { colorOf, themeOf } from '../lib/color';

  let { value, none, onchange }: { value: string; /** What it shows in with no color. */ none: string; onchange: (color: string) => void } = $props();
  const theme = $derived(themeOf(value));
</script>

<div class="own-color">
  <AccentPicker
    label="Color"
    description={theme ? 'The whole app is in this color while it’s open.' : none}
    value={theme}
    onchange={(picked) => onchange(colorOf(picked))}
  />
  {#if theme}<Button variant="ghost" size="sm" onclick={() => onchange('')}>Clear color</Button>{/if}
</div>

<style>
  .own-color {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--mica-space-2);
  }
</style>
