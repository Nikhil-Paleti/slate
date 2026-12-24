<script lang="ts">
  // One label in the Edit labels dialog: its name, changed in place, and
  // Delete. A deleted one stays as a line with Undo while the dialog is open.
  import { Button, Icon, TextField } from 'mica';
  import { tick } from 'svelte';
  import { renameLabel, setLabelsDeleted } from '../lib/labels';
  import type { Replica } from '../lib/replica.svelte';
  import type { Label } from '../lib/types';

  let { replica, label, ondelete }: { replica: Replica; label: Label; ondelete: () => void } = $props();

  let row: HTMLElement | undefined = $state();
  /** What's typed, while it isn't its name: kept when the name can't be used. */
  let typed = $state<string | null>(null);
  let problem = $state('');

  function save() {
    if (typed === null) return;
    problem = renameLabel(replica, label, typed) ?? '';
    if (!problem) typed = null;
  }

  /** The keys stay on this row: its button is a new one each way. */
  async function put(deleted: boolean) {
    typed = null;
    problem = '';
    setLabelsDeleted(replica, [label], deleted);
    if (deleted) ondelete();
    await tick();
    row?.querySelector<HTMLElement>('button')?.focus();
  }
</script>

<li bind:this={row}>
  {#if label.deleted}
    <span class="gone" role="status">Deleted {label.name}</span>
    <Button variant="ghost" size="sm" label="Undo deleting {label.name}" onclick={() => put(false)}>Undo</Button>
  {:else}
    <span class="tag" style:color={label.color || undefined}><Icon name="tag" size="lg" /></span>
    <TextField
      size="sm"
      label="Name of {label.name}"
      hideLabel
      autocomplete="off"
      error={problem || undefined}
      bind:value={() => typed ?? label.name, (text) => ((typed = text), (problem = ''))}
      onblur={save}
      onkeydown={(e: KeyboardEvent) => {
        if (e.key === 'Enter' && !e.isComposing) {
          e.preventDefault();
          save();
        } else if (e.key === 'Escape' && typed !== null) {
          // Takes back what was typed, and leaves the dialog open.
          e.preventDefault();
          e.stopPropagation();
          typed = null;
          problem = '';
        }
      }}
    />
    <Button variant="ghost" size="sm" label="Delete {label.name}" onclick={() => put(true)}>
      {#snippet icon()}<Icon name="trash" />{/snippet}
    </Button>
  {/if}
</li>

<style>
  li {
    display: flex;
    align-items: flex-start;
    gap: var(--mica-space-2);
  }

  li > :global(.mica-field) {
    flex: 1;
    min-width: 0;
  }

  .tag {
    display: inline-flex;
    align-items: center;
    height: var(--mica-control-sm);
  }

  .gone {
    flex: 1;
    min-width: 0;
    line-height: var(--mica-control-sm);
    color: var(--mica-on-surface-variant);
  }
</style>
