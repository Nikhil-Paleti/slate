<script lang="ts">
  import { Badge } from 'mica';
  import type { AgentEdit } from '../lib/persist';
  import { ago, describeAgentEdit } from '../lib/view';
  import Sparkle from './icons/Sparkle.svelte';

  let { edit, now }: { edit: AgentEdit; now: number } = $props();
</script>

<span title="{describeAgentEdit(edit)} {ago(edit.at, now)} ago">
  <Badge variant="soft" color="purple" size="sm">
    {#snippet icon()}<Sparkle />{/snippet}
    {edit.agent} · {ago(edit.at, now)}
  </Badge>
</span>
