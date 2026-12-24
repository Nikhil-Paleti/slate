<script lang="ts">
  // A look back over some days: what was finished and how long it took, when
  // he was at it, where it went, and how plans and estimates held up. It
  // opens on the past 7 days, each number beside the days before. The server
  // works the numbers out (src/review), so this page needs a connection; it
  // asks again when something changes.
  import { untrack } from 'svelte';
  import { Badge, Button, Card, DateField, EmptyState, EstimateBar, Icon, ListGroup, ListRow, PageHeader, ProgressBar, SegmentedControl, Select, SkeletonRows, Stat, Subhead, TreeRow } from 'mica';
  import {
    againstEstimate,
    asked,
    busiestText,
    compared,
    countOf,
    dayText,
    fullDayText,
    type Asked,
    type Kind,
    type Period,
    type Review,
    type Reviewed,
    type Who,
  } from '../lib/look-back';
  import { habitDay } from '../lib/habits';
  import type { Screen } from '../lib/screen.svelte';
  import { formatLength } from '../lib/time';
  import HourGrid from './HourGrid.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const session = $derived(screen.session);

  const PERIODS = [
    { value: 'days_7' as Period, label: '7 days' },
    { value: 'week' as Period, label: 'This week' },
    { value: 'last_week' as Period, label: 'Last week' },
    { value: 'month' as Period, label: 'This month' },
    { value: 'year' as Period, label: 'This year' },
    { value: 'own' as Period, label: 'Own dates' },
  ];
  const COUNTED = [
    { value: 'all' as const, label: 'All' },
    { value: 'created' as const, label: 'Created' },
    { value: 'updated' as const, label: 'Updated' },
    { value: 'finished' as const, label: 'Finished' },
  ];
  const WHOSE = [
    { value: 'both' as const, label: 'Both' },
    { value: 'you' as const, label: 'You' },
    { value: 'agents' as const, label: 'Agents' },
  ];

  let period = $state<Period>('days_7');
  let from = $state<string | undefined>();
  let to = $state<string | undefined>();
  let counted = $state<Kind | 'all'>('all');
  let whose = $state<Who>('both');
  let open = $state<Record<string, boolean>>({});

  const today = $derived(habitDay(screen.now));
  const days = $derived(asked(period, today, screen.weekStart, [from ?? today, to ?? today]));

  // His own dates start from the period that was showing.
  function choose(next: Period) {
    if (next === 'own' && period !== 'own') [from, to] = [days.from, days.to];
    period = next;
  }

  let answer = $state.raw<{ asked: Asked; review: Review } | null>(null);
  let failed = $state(false);
  let again = $state(0);
  let turn = 0;

  const key = $derived(`${days.from}|${days.to}|${days.before}`);
  $effect(() => {
    // Again when the days change, or something new came in or went out.
    void [key, session.replica.cursor, again];
    const mine = ++turn;
    const ask = untrack(() => days);
    session
      .review(ask)
      .then((review) => {
        if (mine !== turn) return;
        answer = { asked: ask, review };
        failed = false;
      })
      .catch(() => {
        if (mine === turn) failed = true;
      });
    return () => {
      turn++;
    };
  });

  const r = $derived(answer?.review);
  const than = $derived(answer?.asked.than ?? '');
  const old = $derived(!!answer && (answer.asked.from !== days.from || answer.asked.to !== days.to));
  const longest = $derived(Math.max(1, ...(r?.spaces ?? []).flatMap((s) => s.topics.map((t) => t.time_ms))));
  /** Changes were only kept from some day in, or after, these days. */
  const partial = $derived(!!r && r.changes_since > new Date(`${r.from}T04:00`).getTime());
  const sinceText = $derived(r ? dayText(habitDay(new Date(r.changes_since)), today) : '');

  function openTask(t: Reviewed) {
    if (!session.replica.tasks.has(t.id)) return;
    ui.selected = t.id;
    ui.open = t.id;
  }

  const closedOn = (ms: number) => fullDayText(habitDay(new Date(ms)));
</script>

{#snippet number(label: string, value: string | number, detail: string | undefined, more: string)}
  <Card variant="filled">
    <Stat size="lg" {label} {value} {detail} />
    <span class="more">{more}</span>
  </Card>
{/snippet}

<main class="review">
  <PageHeader title="Review">
    {#snippet below()}
      <div class="period">
        <!-- A phone has no room for six names side by side. -->
        {#if phone}
          <Select label="Period" size="sm" options={PERIODS} value={period} onchange={choose} />
        {:else}
          <SegmentedControl label="Period" options={PERIODS} value={period} onchange={choose} />
        {/if}
        {#if period === 'own'}
          <DateField label="From" placeholder="From" bind:value={from} size="sm" max={to ?? today} />
          <DateField label="Until" placeholder="Until" bind:value={to} size="sm" min={from} max={today} />
        {:else}
          <span class="dates">{dayText(days.from, today)}{days.from === days.to ? '' : ` to ${dayText(days.to, today)}`}</span>
        {/if}
      </div>
    {/snippet}
  </PageHeader>

  {#if !r}
    {#if failed}
      <EmptyState title="Review needs a connection" description="slate works these numbers out on its server. Everything else here works offline.">
        {#snippet icon()}<Icon name="chart" size="xl" />{/snippet}
        {#snippet action()}<Button onclick={() => again++}>Try again</Button>{/snippet}
      </EmptyState>
    {:else}
      <div class="part"><SkeletonRows count={6} label="Loading the review" /></div>
    {/if}
  {:else}
    <div class="body" class:old aria-busy={old}>
      {#if failed}
        <p class="quiet part">These numbers are from before the connection dropped. <Button variant="ghost" size="sm" onclick={() => again++}>Try again</Button></p>
      {/if}
      <div class="stats">
        {@render number(
          'Tasks finished',
          r.done.toLocaleString('en-US'),
          r.previous ? compared(r.done, r.previous.done, than) : undefined,
          r.done ? `${r.done - r.done_by_agents} by you, ${r.done_by_agents} by agents` : 'None in these days',
        )}
        {@render number(
          'Time spent',
          formatLength(r.time_ms),
          r.previous ? compared(r.time_ms, r.previous.time_ms, than, formatLength) : undefined,
          r.done_untimed ? `${r.done_untimed} of the ${r.done} finished have no time added` : r.time_ms ? 'From the time you added' : 'No time added in these days',
        )}
        {#if r.estimates}
          {@render number(
            'Against your estimates',
            againstEstimate(r.estimates.estimate, r.estimates.time_ms),
            `${formatLength(r.estimates.time_ms)} spent, ${formatLength(r.estimates.estimate * 60_000)} estimated`,
            `Over the ${countOf(r.estimates.tasks, 'finished task')} with both`,
          )}
        {:else}
          {@render number('Against your estimates', 'Not yet', undefined, 'Needs finished tasks with an estimate and time added')}
        {/if}
        {#if r.plans?.planned}
          {@render number(
            'Done on the planned day',
            `${r.plans.kept} of ${r.plans.planned}`,
            r.previous?.plans?.planned ? `${r.previous.plans.kept} of ${r.previous.plans.planned} ${than}` : undefined,
            partial ? `Counted from ${dayText(r.plans.from, today)}` : 'A task moved to another day counts once for each',
          )}
        {:else if r.plans}
          {@render number('Done on the planned day', 'None', undefined, 'No task was planned for these days')}
        {:else}
          {@render number('Done on the planned day', 'Not yet', undefined, `slate keeps planned days since ${sinceText}`)}
        {/if}
      </div>

      <section class="part">
        <div class="hours-head">
          <Subhead title="Active hours" />
          <SegmentedControl label="What to count" size="sm" options={COUNTED} bind:value={counted} />
          <SegmentedControl label="Whose changes" size="sm" options={WHOSE} bind:value={whose} />
        </div>
        <p class="quiet">
          {busiestText(r.hours.busiest[whose][counted], r.hours.rows, whose)}
          {#if partial}slate keeps updates since {sinceText}, so days before that show only what was created and finished.{/if}
        </p>
        <HourGrid rows={r.hours.rows} who={whose} kind={counted} firstHour={r.hours.first_hour} />
      </section>

      <section class="part">
        <Subhead title="Where it went" />
        {#each r.spaces as s (s.space?.id ?? 'none')}
          <ListGroup title={s.space?.name ?? 'No space'} collapsible={false}>
            {#snippet actions()}<span class="sums"><span>{s.done} finished</span><span>{formatLength(s.time_ms)}</span></span>{/snippet}
            {#each s.topics as t (t.topic?.id ?? 'none')}
              {@const id = `${s.space?.id ?? ''}/${t.topic?.id ?? ''}`}
              {@const name = t.topic?.name ?? 'No topic'}
              {@const some = t.done.length + t.worked_on.length > 0}
              <TreeRow
                expanded={some ? !!open[id] : undefined}
                toggleLabel="Tasks in {name}"
                ontoggle={(on) => (open[id] = on)}
                onclick={some ? () => (open[id] = !open[id]) : undefined}
              >
                {name}
                {#snippet end()}
                  {#if t.topic?.finished_at}<Badge color="ok" variant="soft">Topic finished</Badge>{/if}
                  {#if t.canceled}<span>{t.canceled} canceled</span>{/if}
                  <span class="share"><ProgressBar value={t.time_ms} max={longest} label="Time on {name}, beside the most" /></span>
                  <span class="sum">{t.done.length} finished</span>
                  <span class="sum">{formatLength(t.time_ms)}</span>
                {/snippet}
              </TreeRow>
              {#if open[id]}
                {#each [...t.done, ...t.worked_on] as task (task.id)}
                  <TreeRow size="sm" depth={1} onclick={() => openTask(task)}>
                    {task.title || 'Untitled'}
                    {#snippet end()}
                      {#if 'agent' in task && task.agent}<span>{task.agent}</span>{/if}
                      <span>{task.closed_at ? `Done ${closedOn(task.closed_at)}` : 'Not finished'}</span>
                      <span class="sum">{task.time_ms ? formatLength(task.time_ms) : 'No time'}</span>
                    {/snippet}
                  </TreeRow>
                {/each}
              {/if}
            {/each}
          </ListGroup>
        {:else}
          <EmptyState variant="inline" title="Nothing finished in these days" description="Tasks you finish and time you add show up here." />
        {/each}
      </section>

      <div class="two">
        <section class="part">
          <Subhead title="What kept slipping" />
          <p class="quiet">Done, or still open, two days or more after the day you first planned.</p>
          <ListGroup>
            {#each r.slipped.slice(0, 5) as t (t.id)}
              <ListRow onclick={() => openTask(t)}>
                {t.title || 'Untitled'}
                {#snippet description()}
                  Planned for {fullDayText(t.first_planned)}, {t.closed_at ? `done ${closedOn(t.closed_at)}` : t.planned === t.first_planned ? 'still open' : `now ${fullDayText(t.planned)}`}
                {/snippet}
                {#snippet end()}<span>{t.moves ? `Moved ${t.moves === 1 ? 'once' : `${t.moves} times`}` : `${t.days_late} days late`}</span>{/snippet}
              </ListRow>
            {:else}
              <ListRow><span class="quiet">Nothing slipped that far.</span></ListRow>
            {/each}
          </ListGroup>
          {#if r.slipped.length > 5}<p class="quiet">And {r.slipped.length - 5} more.</p>{/if}
        </section>

        <section class="part">
          <Subhead title="Where estimates were off" />
          <p class="quiet">The finished tasks furthest from what you guessed.</p>
          <ListGroup>
            {#each r.estimates?.furthest_off ?? [] as t (t.id)}
              <ListRow onclick={() => openTask(t)}>
                {t.title || 'Untitled'}
                {#snippet description()}{formatLength(t.estimate * 60_000)} estimated, {formatLength(t.time_ms)} spent{/snippet}
                {#snippet end()}<EstimateBar value={t.time_ms} limit={t.estimate * 60_000} label="Time on {t.title || 'Untitled'}" format={formatLength} text={false} />{/snippet}
              </ListRow>
            {:else}
              <ListRow><span class="quiet">{r.estimates ? 'Every one was spot on.' : 'Add time to a finished task that has an estimate, and it shows up here.'}</span></ListRow>
            {/each}
          </ListGroup>
        </section>
      </div>

      <section class="part">
        <Subhead title="Your agents" />
        <p class="quiet">Counted apart from you, so they don’t change your active hours.</p>
        <ListGroup>
          {#each r.agents as a (a.name)}
            <ListRow>
              {a.name}
              {#snippet end()}
                <span class="sum">{a.created} created</span><span class="sum">{a.updated} updated</span><span class="sum">{a.finished} finished</span>
              {/snippet}
            </ListRow>
          {:else}
            <ListRow><span class="quiet">No agent changed anything in these days.</span></ListRow>
          {/each}
        </ListGroup>
      </section>
    </div>
  {/if}
</main>

<style>
  .review {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
    position: relative;
    overflow: auto;
    padding-bottom: var(--page-end, 0);
  }

  .period,
  .hours-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-2) var(--mica-space-3);
  }

  .period {
    padding-bottom: var(--mica-space-1);
  }

  .hours-head > :global(.mica-subhead) {
    margin-right: auto;
  }

  .dates,
  .quiet,
  .more {
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }

  .more {
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
  }

  p.quiet {
    max-width: 76ch;
    margin: 0 0 var(--mica-space-3);
  }

  .body {
    padding-bottom: var(--mica-space-6);
    transition: opacity var(--mica-duration-short3) var(--mica-easing-standard);
  }

  /* The last period's numbers, until the ones asked for come. */
  .old {
    opacity: 0.5;
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(13rem, 1fr));
    gap: var(--mica-space-2);
    padding: var(--mica-space-4);
  }

  .stats > :global(.mica-card) {
    gap: var(--mica-space-1);
  }

  .part {
    padding: var(--mica-space-4) var(--mica-space-4) 0;
  }

  .two {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(22rem, 100%), 1fr));
  }

  .sums {
    display: flex;
    padding-right: var(--mica-space-2);
  }

  .sums > span,
  .sum {
    min-width: 5rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .share {
    width: clamp(3rem, 16vw, 14rem);
  }

  @media (max-width: 640px) {
    .share {
      display: none;
    }

    .sums > span,
    .sum {
      min-width: 3.5rem;
    }
  }
</style>
