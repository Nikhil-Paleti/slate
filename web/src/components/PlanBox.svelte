<script lang="ts">
  // Asks for the estimate and the day a task needs, before the status that
  // needs them is set. Cancel leaves the task or note as it was.
  import { Button, DateField, Dialog } from 'mica';
  import { onDestroy, untrack } from 'svelte';
  import { titleOf } from '../lib/names';
  import { answer, planning, type Asked } from '../lib/planning.svelte';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote } from '../lib/types';
  import EstimateField from './EstimateField.svelte';

  let { screen, asked }: { screen: Screen; asked: Asked } = $props();
  const task = untrack(() => screen.session.replica.tasks.get(asked.id));
  const note = !!task && isNote(task);

  let open = $state(!!task);
  let estimate = $state(task?.estimate ?? null);
  let day = $state(task?.do_on ?? null);

  // Gone with what it was opened from: it doesn't wait for the next time.
  onDestroy(() => {
    if (planning.asked === asked) planning.asked = null;
  });

  function save() {
    if (!estimate || !day) return;
    answer(screen, asked, estimate, day);
    open = false;
  }
</script>

<Dialog
  bind:open
  size="sm"
  title={note ? 'Make it a task' : 'Plan it'}
  description={task ? titleOf(task) : undefined}
  onsubmit={save}
  onclose={() => (planning.asked = null)}
>
  <div class="fields">
    <EstimateField class="estimate" value={estimate} onchange={(m) => (estimate = m)} />
    <DateField label="Day" placeholder="Day" size="sm" weekStart={screen.weekStart} value={day ?? undefined} onchange={(v) => (day = v ?? null)} />
  </div>
  {#if !estimate || !day}<p class="hint">A task needs both.</p>{/if}
  {#snippet footer()}
    <Button onclick={() => (open = false)}>Cancel</Button>
    <Button type="submit" variant="primary" disabled={!estimate || !day}>{note ? 'Make it a task' : 'Save'}</Button>
  {/snippet}
</Dialog>

<style>
  .fields {
    display: flex;
    flex-wrap: wrap;
    gap: var(--mica-space-2);
  }

  .fields :global(.estimate) {
    width: 136px;
  }

  .hint {
    margin: var(--mica-space-2) 0 0;
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-on-surface-variant);
  }
</style>
