<script lang="ts">
  import type { AgentEdit } from '../lib/persist';
  import { ago, describeAgentEdit } from '../lib/view';
  import Sparkle from './icons/Sparkle.svelte';

  let { edit, now }: { edit: AgentEdit; now: number } = $props();
</script>

<span class="mark" title="{describeAgentEdit(edit)} {ago(edit.at, now)} ago">
  <Sparkle />{edit.agent} · {ago(edit.at, now)}
</span>

<style>
  .mark {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11.5px;
    color: var(--agent);
    white-space: nowrap;
  }
</style>
