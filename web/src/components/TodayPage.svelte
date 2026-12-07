<script lang="ts">
  // The iPhone's first screen: the day's date, what's late or due, what's
  // under way, and what comes next, in the space showing.
  import { Button, EmptyState, ListGroup, PageHeader, Subhead } from 'mica';
  import { checkIn, tap } from '../lib/habits';
  import type { Screen } from '../lib/screen.svelte';
  import type { Habit } from '../lib/types';
  import { projectColor } from '../lib/view';
  import { longDate, todaySections } from '../lib/today';
  import IssueRow from './IssueRow.svelte';
  import HabitRing from './icons/HabitRing.svelte';
  import Sparkle from './icons/Sparkle.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const sections = $derived(todaySections(screen.spaceIssues, screen.now));
  /** Today's habits: the ones it asks for, and any already ticked. */
  const habits = $derived(
    screen.habits.filter((h) => {
      const t = screen.habitStats.get(h.id)?.today;
      return t && (t.due || t.count > 0 || t.skipped);
    }),
  );
  const habitsDone = $derived(habits.filter((h) => screen.habitStats.get(h.id)?.today.done).length);

  // A tap ticks; holding a ring for half a second skips the day (or takes the skip back).
  const HOLD_MS = 500;
  let holdTimer: ReturnType<typeof setTimeout> | null = null;
  let held = false;

  function press(h: Habit) {
    held = false;
    holdTimer = setTimeout(() => {
      held = true;
      const skipped = screen.habitStats.get(h.id)?.today.skipped;
      checkIn(screen.session.replica, h, screen.day, { skipped: !skipped });
    }, HOLD_MS);
  }

  function release() {
    if (holdTimer) clearTimeout(holdTimer);
    holdTimer = null;
  }

  function click(h: Habit) {
    if (held) held = false;
    else tap(screen.session.replica, h, screen.day);
  }

  const count = (key: string) => sections.find((s) => s.key === key)?.issues.length ?? 0;
  const summary = $derived.by(() => {
    const parts: string[] = [];
    if (count('overdue')) parts.push(`${count('overdue')} overdue`);
    if (count('today')) parts.push(`${count('today')} due today`);
    if (count('progress')) parts.push(`${count('progress')} in progress`);
    return parts.length ? parts.join(', ') : 'Nothing due today';
  });
</script>

<main class="today">
  <PageHeader
    title="Today"
    description="{longDate(screen.now)} · {screen.session.loaded ? summary : 'Loading your issues…'}"
  />

  {#if habits.length}
    <section class="habits">
      <Subhead title="Habits">
        {#snippet actions()}
          <small class="n">{habitsDone} of {habits.length}</small>
          <Button variant="ghost" size="sm" class="to" onclick={() => ui.showHabits()}>Show all</Button>
        {/snippet}
      </Subhead>
      <div class="rings">
        {#each habits as h (h.id)}
          {@const t = screen.habitStats.get(h.id)!.today}
          <button
            type="button"
            class="hab"
            style:--c={projectColor(h.id)}
            aria-label="{h.name}: {t.done ? 'done' : t.skipped ? 'skipped' : 'tick'}"
            aria-pressed={t.done}
            onpointerdown={() => press(h)}
            onpointerup={release}
            onpointerleave={release}
            oncontextmenu={(e) => e.preventDefault()}
            onclick={() => click(h)}
          >
            <HabitRing count={t.count} target={h.target} skipped={t.skipped} size={46} />
            <span>{h.name}</span>
          </button>
        {/each}
      </div>
    </section>
  {/if}

  {#if screen.counts.agents}
    <Button onclick={() => ui.showView('agents')}>
      {#snippet icon()}<Sparkle />{/snippet}
      {screen.counts.agents === 1 ? '1 issue' : `${screen.counts.agents} issues`} changed by agents
    </Button>
  {/if}

  {#each sections as section (section.key)}
    <ListGroup title={section.name} count={section.issues.length} collapsible={false}>
      {#each section.issues as issue (issue.id)}
        <IssueRow
          {issue}
          key={screen.key(issue)}
          child={false}
          selected={ui.selected === issue.id}
          labels={screen.labelsOf(issue)}
          project={screen.projectOf(issue)}
          progress={screen.progressOf(issue)}
          checklist={screen.checklistProgressOf(issue)}
          time={screen.timeOf(issue)}
          running={screen.running?.issue_id === issue.id}
          mark={screen.markOf(issue)}
          showSpace={screen.space === 'all'}
          now={screen.now}
          onselect={() => (ui.selected = issue.id)}
          onopen={() => (ui.open = issue.id)}
        />
      {/each}
    </ListGroup>
  {:else}
    {#if screen.session.loaded}
      <EmptyState title="Nothing left for today" description="You're all caught up." />
    {/if}
  {/each}
</main>

<style>
  .today {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
    padding-bottom: var(--mica-space-6);
  }

  .habits,
  .today > :global(.button) {
    margin: 0 var(--mica-space-4);
  }

  .n {
    color: var(--mica-text-2);
  }

  .rings {
    display: flex;
    gap: var(--mica-space-2);
    overflow-x: auto;
    padding: var(--mica-space-1) 0;
    scrollbar-width: none;
  }

  /* A habit's ring and name; the ring is the whole control. */
  .hab {
    flex: none;
    width: 70px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--mica-space-1);
    padding: 0;
    border: 0;
    background: none;
    color: var(--mica-text-2);
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
    touch-action: manipulation;
  }

  .hab span {
    font: var(--mica-type-caption);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
