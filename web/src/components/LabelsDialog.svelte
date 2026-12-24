<script lang="ts">
  // Edit labels: every label, to rename or delete. A name saves as its field
  // is left.
  import { Button, Dialog } from 'mica';
  import { untrack } from 'svelte';
  import { setLabelsDeleted } from '../lib/labels';
  import type { Screen } from '../lib/screen.svelte';
  import type { Label } from '../lib/types';
  import LabelRow from './LabelRow.svelte';

  let { screen, onclose }: { screen: Screen; onclose: () => void } = $props();
  const replica = $derived(screen.session.replica);

  // As it opened, so a row keeps its place when its name changes or it's deleted.
  const ids = untrack(() => screen.labels.map((l) => l.id));
  const labels = $derived(ids.flatMap((id) => replica.labels.get(id) ?? []));
  let open = $state(true);
  const deleted = new Set<string>();

  function close() {
    onclose();
    const gone = [...deleted].flatMap((id): Label[] => {
      const l = replica.labels.get(id);
      return l?.deleted ? [l] : [];
    });
    if (gone.length)
      screen.ui.say(gone.length === 1 ? `Deleted the label ${gone[0]!.name}` : `Deleted ${gone.length} labels`, () => setLabelsDeleted(replica, gone, false));
  }
</script>

<Dialog bind:open title="Edit labels" size="sm" onclose={close}>
  {#if labels.length}
    <ul>
      {#each labels as label (label.id)}
        <LabelRow {replica} {label} ondelete={() => deleted.add(label.id)} />
      {/each}
    </ul>
    <p>Deleting a label takes it off its cards. The cards stay.</p>
  {:else}
    <p>No labels yet. Type a name in a card’s Labels to make one.</p>
  {/if}
  {#snippet footer()}
    <Button variant="primary" onclick={() => (open = false)}>Done</Button>
  {/snippet}
</Dialog>

<style>
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
    list-style: none;
    margin: 0;
    padding: 0;
  }

  p {
    margin: 0;
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-on-surface-variant);
  }

  ul + p {
    margin-top: var(--mica-space-3);
  }
</style>
