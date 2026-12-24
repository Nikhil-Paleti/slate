<script lang="ts">
  // How long a task takes: the usual lengths in a list, or any other typed
  // in the same box ("1h 10m").
  import { Combobox, formatDuration, parseDuration } from 'mica';
  import { MAX_ESTIMATE } from '../lib/actions';

  let {
    value,
    onchange,
    clearable = false,
    placeholder = 'Estimate',
    id,
    quiet = false,
    class: className,
  }: {
    /** Minutes. */
    value: number | null;
    onchange: (minutes: number | null) => void;
    /** Offers to take it away again. */
    clearable?: boolean;
    placeholder?: string;
    id?: string;
    /** Without its box, for a row that has the rest. */
    quiet?: boolean;
    class?: string;
  } = $props();

  const USUAL = [15, 30, 45, 60, 120, 240];
  const options = $derived([
    ...(clearable && value !== null ? [{ value: null, label: 'No estimate' }] : []),
    // One of another length is in the list too, so the box can show it.
    ...(value === null || USUAL.includes(value) ? USUAL : [...USUAL, value].sort((a, b) => a - b)).map((m) => ({
      value: m as number | null,
      label: formatDuration(m),
    })),
  ]);

  let text = $state('');
  /** Minutes in what was typed, if it's a length a task can have. */
  const typed = $derived.by(() => {
    const m = parseDuration(text);
    return m !== null && m >= 1 && m <= MAX_ESTIMATE ? m : null;
  });
</script>

<Combobox
  {id}
  size="sm"
  label="Estimate"
  {placeholder}
  {quiet}
  class={className}
  {options}
  bind:value={() => value ?? undefined, (m) => onchange(m ?? null)}
  oninput={(e: Event & { currentTarget: HTMLInputElement }) => (text = e.currentTarget.value)}
  oncreate={typed ? () => onchange(typed) : undefined}
  labels={{ create: () => formatDuration(typed ?? 0), empty: 'Try 45m or 1h 30m' }}
/>
