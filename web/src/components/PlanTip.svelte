<script lang="ts">
  // One line about the tasks that have no estimate or no day, and a way to them.
  import { Button } from 'mica';

  let { text, onshow }: { text: string; onshow: () => void } = $props();
</script>

<div class="tip">
  <span>{text}</span>
  <Button variant="ghost" size="sm" onclick={onshow}>Show them</Button>
</div>

<style>
  .tip {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
    padding-inline: var(--mica-space-4);
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }
</style>
