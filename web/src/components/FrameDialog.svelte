<script lang="ts">
  // A frame's name, color and lane, opened by double-clicking its header (or
  // Enter on it), and as a new frame is drawn. A lane ties the frame to a
  // status: a task moved into it takes that status. Enter saves.
  import { Button, Dialog, Select, TextField } from 'mica';
  import { untrack } from 'svelte';
  import { COLOR_OPTIONS } from '../lib/habits';
  import type { Replica } from '../lib/replica.svelte';
  import { TASK_STATUSES, type TaskStatus } from '../lib/types';
  import { STATUS_NAMES } from '../lib/view';

  let {
    replica,
    frameId,
    fresh = false,
    onclose,
  }: {
    replica: Replica;
    frameId: string;
    /** A frame just drawn: closing without saving takes it back off the canvas. */
    fresh?: boolean;
    onclose: () => void;
  } = $props();
  let saved = false;

  const NO_LANE = 'none';
  const LANE_OPTIONS = [
    { value: NO_LANE, label: 'No lane' },
    ...TASK_STATUSES.map((s) => ({ value: s, label: `${STATUS_NAMES[s]} lane` })),
  ];

  const start = untrack(() => replica.frames.get(frameId));
  let open = $state(true);
  let name = $state(start?.name ?? '');
  let color = $state(start?.color || 'gray');
  let lane = $state<string>(start?.lane ?? NO_LANE);

  /** Cancel or Esc on a frame just drawn takes it back; then the dialog goes. */
  function takeBack() {
    if (fresh && !saved) replica.edit('frame', frameId, { deleted: true });
    saved = true;
  }

  function close() {
    takeBack();
    onclose();
  }

  function save() {
    const f = replica.frames.get(frameId);
    if (f && !f.deleted) {
      replica.edit('frame', frameId, {
        name: name.trim(),
        color: color === 'gray' && !f.color ? '' : color,
        lane: lane === NO_LANE ? null : (lane as TaskStatus),
      });
    }
    saved = true;
    open = false;
  }
</script>

<Dialog bind:open title={fresh ? 'New frame' : start?.name ? `Edit ${start.name}` : 'Frame'} size="sm" onclose={close} onsubmit={save}>
  <div class="fields">
    <TextField
      label="Name"
      value={name}
      placeholder="Frame name"
      autofocus
      oninput={(e: Event & { currentTarget: HTMLInputElement }) => (name = e.currentTarget.value)}
    />
    <Select id="frame-color" label="Color" showLabel options={COLOR_OPTIONS} bind:value={color} />
    <Select
      id="frame-lane"
      label="Lane"
      showLabel
      options={LANE_OPTIONS}
      bind:value={lane}
    />
  </div>
  {#snippet footer()}
    <Button onclick={() => (takeBack(), (open = false))}>Cancel</Button>
    <Button variant="primary" type="submit">Save</Button>
  {/snippet}
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-5);
  }
</style>
