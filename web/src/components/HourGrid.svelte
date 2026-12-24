<script lang="ts">
  // A grid of days by hours: the deeper a square, the more changes in that
  // hour. Pointing at one, or moving over them with the arrow keys, says what
  // they were. It's a table underneath, so a screen reader reads the numbers.
  // mica has no such grid yet; its colors are mica's, as its YearGrid's are.
  import { Tooltip } from 'mica';
  import { countOf, fullDayText, inHour, hourText, rowName, rowText, type HourRow, type Kind, type Who } from '../lib/look-back';
  import { formatLength } from '../lib/time';

  let { rows, who, kind, firstHour }: { rows: HourRow[]; who: Who; kind: Kind | 'all'; firstHour: number } = $props();

  const KINDS: Kind[] = ['created', 'updated', 'finished'];
  const STEPS = 4;
  const HOURS = Array.from({ length: 24 }, (_, h) => h);

  const shown = $derived(kind === 'all' ? KINDS : [kind]);
  const cells = $derived(rows.map((r) => HOURS.map((h) => shown.reduce((n, k) => n + inHour(r, who, k, h), 0))));
  const most = $derived(Math.max(1, ...cells.flat()));

  /** The square the keyboard is on, `[row, hour]`. */
  let at = $state<[number, number]>([0, 0]);
  let body = $state<HTMLElement | null>(null);
  /** The square the tooltip is on, and what it says. */
  let over = $state<{ row: number; hour: number } | null>(null);

  function says(r: number, h: number): string {
    const row = rows[r]!;
    const parts = shown.filter((k) => inHour(row, who, k, h)).map((k) => `${inHour(row, who, k, h)} ${k}`);
    const day = row.day ? fullDayText(row.day) : rowName(row, rows);
    return `${day}, ${hourText(h + firstHour)} to ${hourText(h + firstHour + 1)}: ${parts.join(', ') || 'nothing'}`;
  }

  function move(e: KeyboardEvent) {
    const step = { ArrowLeft: [0, -1], ArrowRight: [0, 1], ArrowUp: [-1, 0], ArrowDown: [1, 0] }[e.key];
    if (!step) return;
    e.preventDefault();
    const row = Math.min(rows.length - 1, Math.max(0, at[0] + step[0]!));
    const hour = Math.min(23, Math.max(0, at[1] + step[1]!));
    at = [row, hour];
    body?.querySelector<HTMLElement>(`[data-at="${row}-${hour}"]`)?.focus();
  }

  const spot = (e: Event) => {
    const [row, hour] = ((e.target as HTMLElement).dataset.at ?? '').split('-').map(Number);
    return row === undefined || hour === undefined || Number.isNaN(row) ? null : { row, hour };
  };
  // Shorter data than before must not leave the keyboard on a row that's gone.
  const home = $derived<[number, number]>(at[0] < rows.length ? at : [0, 0]);
</script>

<table class="hours">
  <thead>
    <tr>
      <td class="day"></td>
      {#each HOURS.filter((h) => h % 3 === 0) as h (h)}<th scope="colgroup" colspan="3">{hourText(h + firstHour)}</th>{/each}
      <th scope="col" class="sum">Finished</th>
      <th scope="col" class="sum">Time</th>
    </tr>
  </thead>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions (the squares take the focus; the keys and the pointer are read here) -->
  <tbody
    bind:this={body}
    onkeydown={move}
    onpointerover={(e) => (over = spot(e))}
    onpointerleave={() => (over = null)}
    onfocusin={(e) => (over = spot(e))}
    onfocusout={() => (over = null)}
  >
    {#each rows as row, r (row.day ?? row.weekday)}
      <tr>
        <th scope="row" class="day">{rowText(row)}</th>
        {#each HOURS as h (h)}
          {@const n = cells[r]![h]!}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex (one square at a time takes the focus, for the arrow keys) -->
          <td
            class="hour"
            data-at="{r}-{h}"
            data-step={n ? Math.ceil((n / most) * STEPS) : undefined}
            tabindex={r === home[0] && h === home[1] ? 0 : -1}
            aria-label={says(r, h)}
            onfocus={() => (at = [r, h])}
          >
            {#if over?.row === r && over.hour === h}
              <Tooltip open content={says(r, h)}>
                {#snippet trigger(props)}<span {...props} tabindex="-1" class="point"></span>{/snippet}
              </Tooltip>
            {/if}
          </td>
        {/each}
        <td class="sum">{row.done || ''}</td>
        <td class="sum">{row.time_ms ? formatLength(row.time_ms) : ''}</td>
      </tr>
    {/each}
  </tbody>
</table>
<p class="key" aria-hidden="true">
  Fewer{#each [0, 1, 2, 3, 4] as step (step)}<i class="hour" data-step={step || undefined}></i>{/each}More
</p>
<p class="visually-hidden">The deepest square is {countOf(most, 'change')}.</p>

<style>
  .hours {
    width: 100%;
    table-layout: fixed;
    border-collapse: separate;
    border-spacing: 2px;
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
  }

  th {
    padding: 0;
    font-weight: inherit;
    text-align: left;
    white-space: nowrap;
  }

  .day {
    width: 3.75rem;
  }

  .sum {
    width: 4rem;
    padding: 0;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .hour {
    position: relative;
    height: 26px;
    padding: 0;
    border-radius: var(--mica-shape-extra-small);
    background: var(--mica-surface-container-highest);
  }

  .hour[data-step='1'] {
    background: color-mix(in srgb, var(--mica-primary) 28%, var(--mica-surface));
  }

  .hour[data-step='2'] {
    background: color-mix(in srgb, var(--mica-primary) 50%, var(--mica-surface));
  }

  .hour[data-step='3'] {
    background: color-mix(in srgb, var(--mica-primary) 75%, var(--mica-surface));
  }

  .hour[data-step='4'] {
    background: var(--mica-primary);
  }

  td.hour:hover {
    outline: var(--mica-line-width) solid var(--mica-on-surface-variant);
  }

  td.hour:focus-visible {
    outline: var(--mica-focus-outline);
    outline-offset: 0;
  }

  .point {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .key {
    display: flex;
    align-items: center;
    gap: var(--mica-space-1);
    margin: var(--mica-space-2) 0 0 calc(3.75rem + 4px);
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
  }

  .key .hour {
    width: 16px;
    height: 12px;
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  /* A phone keeps the squares and drops the two sums, which the lists under
     the grid have too. */
  @media (max-width: 640px) {
    .hours {
      border-spacing: 1px;
    }

    .day {
      width: 2.75rem;
    }

    .sum {
      display: none;
    }

    .key {
      margin-left: calc(2.75rem + 2px);
    }
  }
</style>
