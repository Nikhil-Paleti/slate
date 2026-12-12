<script lang="ts">
  // A task panel in a SplitView, as App draws it, for tests of the panel
  // beside the list on wide screens.
  import { SplitView } from 'mica';
  import TaskPanel from '../../components/TaskPanel.svelte';
  import type { Screen } from '../screen.svelte';

  let { screen }: { screen: Screen } = $props();
  const task = $derived(screen.ui.open ? screen.session.replica.tasks.get(screen.ui.open) : undefined);
</script>

<SplitView bind:width={screen.ui.panelWidth}>
  <button type="button" class="row">List</button>
  {#snippet panel()}
    {#if task}<TaskPanel {screen} {task} />{/if}
  {/snippet}
</SplitView>
