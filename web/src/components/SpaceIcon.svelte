<script lang="ts">
  // A space's icon, in the theme's color: on its own, or on a tile beside its name.
  import { Icon, IconChip, iconPath } from 'mica';
  import '../lib/glyphs';
  import { THEME } from '../lib/color';
  import type { Space } from '../lib/types';

  let {
    space,
    size = 'lg',
    filled = false,
    tile = false,
  }: { space: Space; size?: 'md' | 'lg' | 'xl'; filled?: boolean; tile?: boolean } = $props();
  const glyph = $derived(space.icon && iconPath(space.icon) ? space.icon : 'target');
</script>

{#if tile}
  <IconChip icon={glyph} color={THEME} size={size === 'xl' ? 'md' : 'sm'} />
{:else}
  <Icon name={glyph} {size} {filled} color={THEME} />
{/if}
