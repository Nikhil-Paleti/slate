<script lang="ts">
  import type { IssueStatus } from '../../lib/types';
  import { STATUS_NAMES } from '../../lib/view';

  let { status }: { status: IssueStatus } = $props();
</script>

<span class="s {status}" role="img" aria-label={STATUS_NAMES[status]}></span>

<style>
  .s {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 1.6px solid var(--mica-text-2);
    flex: none;
    display: inline-block;
  }

  .backlog {
    border-style: dashed;
  }

  .in_progress {
    border-color: var(--status-progress);
    background: conic-gradient(var(--status-progress) 0 50%, transparent 0);
    background-clip: content-box;
    padding: 2px;
  }

  .done,
  .canceled {
    border-color: var(--status-done);
    background: var(--status-done);
    position: relative;
  }

  .canceled {
    border-color: var(--mica-text-2);
    background: var(--mica-text-2);
  }

  .done::after {
    content: '';
    position: absolute;
    left: 3.6px;
    top: 1.2px;
    width: 3px;
    height: 6px;
    border: solid var(--mica-on-accent);
    border-width: 0 1.6px 1.6px 0;
    transform: rotate(45deg);
  }

  .canceled::after {
    content: '';
    position: absolute;
    left: 2.5px;
    top: 4.6px;
    width: 6px;
    height: 1.6px;
    background: var(--mica-on-accent);
    transform: rotate(45deg);
    box-shadow: 0 0 0 0 var(--mica-on-accent);
  }
</style>
