<script lang="ts">
  // The iPhone's first screen: the day's date, what's late or due, what's
  // under way, and what comes next, in the space showing.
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
    return parts.length ? parts.join(', ') : 'Nothing due today.';
  });
</script>

<main class="today">
  <header>
    <p class="date">{longDate(screen.now)}</p>
    <h1>Today</h1>
    <p class="sum">{screen.session.loaded ? summary : 'Loading your issues…'}</p>
  </header>

  {#if habits.length}
    <section class="habits">
      <h2>
        <button type="button" class="to" onclick={() => ui.showHabits()}>Habits</button>
        <span class="n">{habitsDone} of {habits.length}</span>
      </h2>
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
    <button type="button" class="agents" onclick={() => ui.showView('agents')}>
      <Sparkle />
      {screen.counts.agents === 1 ? '1 issue' : `${screen.counts.agents} issues`} changed by agents
      <span class="go" aria-hidden="true">›</span>
    </button>
  {/if}

  {#each sections as section (section.key)}
    <section>
      <h2 class:late={section.key === 'overdue'}>{section.name}<span class="n">{section.issues.length}</span></h2>
      <div class="box">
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
      </div>
    </section>
  {:else}
    {#if screen.session.loaded}
      <p class="clear">You're clear. Tap + to add something.</p>
    {/if}
  {/each}
</main>

<style>
  .today {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    padding: 8px 16px 24px;
  }

  header {
    padding: 8px 4px 12px;
  }

  .date {
    margin: 0;
    font-size: var(--mica-font-size-sm);
    font-weight: 600;
    color: var(--mica-text-2);
    text-transform: uppercase;
    letter-spacing: 0.02em;
  }

  h1 {
    margin: 2px 0 4px;
    font-size: 30px;
    font-weight: 700;
  }

  .sum {
    margin: 0;
    color: var(--mica-text-2);
    font-size: var(--mica-font-size-md);
  }

  .agents {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    margin-bottom: 14px;
    padding: 10px 12px;
    border-radius: var(--mica-radius-xl);
    background: color-mix(in srgb, var(--agent) 12%, transparent);
    color: var(--agent);
    font-size: var(--mica-font-size-md);
    font-weight: 500;
    text-align: left;
  }

  .go {
    margin-left: auto;
  }

  section {
    margin-bottom: 16px;
  }

  h2 {
    display: flex;
    align-items: baseline;
    gap: 6px;
    margin: 0 4px 6px;
    font-size: var(--mica-font-size-md);
    font-weight: 600;
  }

  h2.late {
    color: var(--overdue);
  }

  .n {
    color: var(--mica-text-2);
    font-weight: 400;
  }

  .box {
    border-radius: var(--mica-radius-xl);
    background: var(--mica-raised);
    overflow: hidden;
    box-shadow: inset 0 0 0 1px var(--mica-line);
  }

  .to {
    font: inherit;
    color: inherit;
  }

  .rings {
    display: flex;
    gap: 6px;
    overflow-x: auto;
    padding: 2px 0 4px;
    scrollbar-width: none;
  }

  .hab {
    flex: none;
    width: 70px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    user-select: none;
    -webkit-user-select: none;
    -webkit-touch-callout: none;
    touch-action: manipulation;
  }

  .hab span {
    max-width: 100%;
    font-size: var(--mica-font-size-xs);
    color: var(--mica-text-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .clear {
    margin: 40px 0;
    text-align: center;
    color: var(--mica-text-2);
  }
</style>
