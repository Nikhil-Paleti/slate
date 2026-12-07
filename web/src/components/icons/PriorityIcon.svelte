<script lang="ts">
  import type { Priority } from '../../lib/types';
  import { PRIORITY_NAMES } from '../../lib/view';

  let { priority }: { priority: Priority } = $props();
  /** Bars filled: low 1, medium 2, high 3. */
  const filled = $derived(({ 0: 0, 1: 3, 2: 3, 3: 2, 4: 1 } as const)[priority]);
</script>

{#if priority === 1}
  <span class="pu" role="img" aria-label="Urgent">!</span>
{:else}
  <span class="pr" class:none={priority === 0} role="img" aria-label={PRIORITY_NAMES[priority]}>
    <i class:on={filled >= 1}></i><i class:on={filled >= 2}></i><i class:on={filled >= 3}></i>
  </span>
{/if}

<style>
  .pr {
    display: inline-flex;
    align-items: flex-end;
    gap: 1.5px;
    width: 14px;
    height: 12px;
    flex: none;
  }

  i {
    width: 3px;
    border-radius: 1px;
    background: var(--mica-gray-5);
  }

  i:nth-child(1) {
    height: 5px;
  }

  i:nth-child(2) {
    height: 8px;
  }

  i:nth-child(3) {
    height: 11px;
  }

  i.on {
    background: var(--mica-text);
  }

  .none i {
    height: 2px;
  }

  .pu {
    width: 14px;
    height: 14px;
    border-radius: 4px;
    background: var(--urgent);
    color: var(--mica-on-accent);
    font: 700 10px/14px var(--mica-font-sans);
    text-align: center;
    flex: none;
  }
</style>
