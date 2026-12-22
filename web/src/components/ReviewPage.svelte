<script lang="ts">
  // What got done in a period, for a yearly look back: totals at the top,
  // then each interest with its projects, how many tasks each finished and
  // the time tracked on it. Archived work counts like any other. Show tasks
  // lists each project's finished tasks under it. A project opens its page,
  // a task its panel.
  import { Badge, Button, DateField, EmptyState, Icon, ListGroup, ListRow, PageHeader, SegmentedControl, Select, Stat } from 'mica';
  import { review, periodDays, reviewToday, type Period } from '../lib/review';
  import type { Screen } from '../lib/screen.svelte';
  import { formatLength } from '../lib/time';
  import type { Task } from '../lib/types';
  import { dayLabel } from '../lib/view';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);

  let period = $state<Period>('year');
  let from = $state<string | undefined>();
  let to = $state<string | undefined>();
  let showTasks = $state(false);

  const PERIODS = [
    { value: 'year' as Period, label: 'This year' },
    { value: 'last_year' as Period, label: 'Last year' },
    { value: 'months_6' as Period, label: '6 months' },
    { value: 'months_12' as Period, label: '12 months' },
    { value: 'custom' as Period, label: 'Custom' },
  ];
  const today = $derived(reviewToday(screen.now));
  const days = $derived.by<[string, string]>(() => {
    if (period !== 'custom') return periodDays(period, today);
    return [from ?? today, to ?? today];
  });

  // Custom starts from the period that was showing.
  function choose(next: Period) {
    if (next === 'custom' && period !== 'custom') [from, to] = days;
    period = next;
  }

  const result = $derived(review(replica, days[0], days[1], screen.now.getTime(), screen.space ?? 'all'));
  const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

  function openTask(t: Task) {
    ui.selected = t.id;
    ui.open = t.id;
  }
</script>

<main class="review">
  <PageHeader title="Review">
    {#snippet below()}
      <div class="period" class:phone>
        <!-- A phone has no room for five names side by side. -->
        {#if phone}
          <Select label="Period" size="sm" options={PERIODS} value={period} onchange={choose} />
        {:else}
          <SegmentedControl label="Period" options={PERIODS} value={period} onchange={choose} />
        {/if}
        {#if period === 'custom'}
          <DateField label="From" placeholder="From" bind:value={from} size="sm" max={to} />
          <DateField label="Until" placeholder="Until" bind:value={to} size="sm" min={from} />
        {/if}
        <Button variant="ghost" onclick={() => (showTasks = !showTasks)}>{showTasks ? 'Hide tasks' : 'Show tasks'}</Button>
      </div>
    {/snippet}
  </PageHeader>

  <div class="stats">
    <Stat label="Tasks done" value={result.done} />
    <Stat label="Time tracked" value={formatLength(result.timeMs)} />
    <Stat label="Topics finished" value={result.projectsFinished} />
    <Stat label="Canceled" value={result.canceled} />
  </div>

  {#if !result.interests.length}
    <EmptyState title="Nothing finished in this period" description="Tasks you finish and time you track show up here.">
      {#snippet icon()}<Icon name="chart" size="xl" />{/snippet}
    </EmptyState>
  {:else}
    {#each result.interests as group (group.interest?.id ?? 'none')}
      <ListGroup title={group.interest?.name ?? 'No area'} count={group.done}>
        {#each group.projects as p (p.project?.id ?? 'none')}
          {#if p.project}
            {@const project = p.project}
            <ListRow onclick={() => ui.showProject(project.id)}>
              {#snippet leading()}<Icon name="projects" size="lg" />{/snippet}
              <span class="name">{project.name}</span>
              {#snippet description()}
                {count(p.done.length, 'task done', 'tasks done')}{#if p.timeMs}{' · '}{formatLength(p.timeMs)}{/if}{#if p.canceled}{' · '}{p.canceled} canceled{/if}
              {/snippet}
              {#snippet end()}
                {#if p.finishedAt != null}<Badge color="ok" variant="soft">Finished {dayLabel(p.finishedAt, screen.now)}</Badge>{/if}
              {/snippet}
            </ListRow>
          {:else}
            <ListRow>
              {#snippet leading()}<Icon name="inbox" size="lg" />{/snippet}
              <span class="name">No topic</span>
              {#snippet description()}
                {count(p.done.length, 'task done', 'tasks done')}{#if p.timeMs}{' · '}{formatLength(p.timeMs)}{/if}{#if p.canceled}{' · '}{p.canceled} canceled{/if}
              {/snippet}
            </ListRow>
          {/if}
          {#if showTasks}
            {#each p.done as t (t.id)}
              <ListRow size="sm" class="review-task" onclick={() => openTask(t)}>
                {#snippet leading()}<Icon name="check" size="lg" />{/snippet}
                <span class="name"><span class="key mono">{screen.key(t)}</span> {t.title || 'Untitled'}</span>
              </ListRow>
            {/each}
          {/if}
        {/each}
      </ListGroup>
    {/each}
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

  .period {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-2);
    padding-bottom: var(--mica-space-1);
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr));
    gap: var(--mica-space-4);
    padding: var(--mica-space-4);
  }

  /* The lists' edges line up with the page's title. */
  .review > :global(.mica-list-group) {
    margin: 0 var(--mica-space-4);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .key {
    color: var(--mica-on-surface-variant);
  }

  :global(.review-task) {
    padding-left: var(--mica-space-6);
  }
</style>
