<script lang="ts">
  // "Blocked by Get the drill back" under a task's title, while that is open.
  // A press opens the first task in the way.
  import { ParentLine } from 'mica';
  import { PLAIN_WORDS } from '../lib/names';
  import { blockedText } from '../lib/relations';
  import type { Task } from '../lib/types';

  let { blockers, onopen, maxWidth = 360 }: { blockers: readonly Task[]; onopen: (task: Task) => void; maxWidth?: number } = $props();
  const text = $derived(blockedText(blockers));
</script>

{#if text}<ParentLine tag="" title={text} labels={PLAIN_WORDS} {maxWidth} onclick={() => onopen(blockers[0]!)} />{/if}
