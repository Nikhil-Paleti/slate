<script lang="ts">
  // An area's icon in its color: on its own, or on a tile beside its name.
  import { Icon, IconChip, colorShades, iconPath } from 'mica';
  import '../lib/glyphs';
  import { interestHue } from '../lib/interests';
  import type { Interest } from '../lib/types';

  let {
    area,
    size = 'lg',
    filled = false,
    tile = false,
  }: { area: Interest; size?: 'md' | 'lg' | 'xl'; filled?: boolean; tile?: boolean } = $props();
  const glyph = $derived(area.icon && iconPath(area.icon) ? area.icon : 'target');
</script>

{#if tile}
  <IconChip icon={glyph} color={interestHue(area)} size={size === 'xl' ? 'md' : 'sm'} />
{:else}
  <Icon name={glyph} {size} {filled} color={colorShades(interestHue(area)).text} />
{/if}
