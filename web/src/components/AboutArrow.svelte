<script lang="ts">
  // The arrow in a space's or a topic's header that takes its description off
  // the page, and brings it back. Each one is remembered on this device.
  import { Button, Icon } from 'mica';
  import type { Ui } from '../lib/ui.svelte';

  let { ui, id }: { ui: Ui; id: string } = $props();
  const hidden = $derived(ui.hiddenAbouts.includes(id));
</script>

<Button
  variant="ghost"
  size="sm"
  label={hidden ? 'Show description' : 'Hide description'}
  aria-expanded={!hidden}
  onclick={() => ui.hideAbout(id, !hidden)}
>
  {#snippet icon()}<Icon name={hidden ? 'chevron-down' : 'chevron-up'} />{/snippet}
</Button>
