<script lang="ts">
  // The iPhone's first screen: the day's date, what's late or due, what's
  // under way, and what comes next, in the space showing.
  import type { Screen } from '../lib/screen.svelte';
  import { longDate, todaySections } from '../lib/today';
  import IssueRow from './IssueRow.svelte';
  import Sparkle from './icons/Sparkle.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const sections = $derived(todaySections(screen.spaceIssues, screen.now));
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
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--sub);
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
    color: var(--sub);
    font-size: var(--text);
  }

  .agents {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    margin-bottom: 14px;
    padding: 10px 12px;
    border-radius: var(--radius-box);
    background: color-mix(in srgb, var(--agent) 12%, transparent);
    color: var(--agent);
    font-size: var(--text);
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
    font-size: var(--text);
    font-weight: 600;
  }

  h2.late {
    color: var(--overdue);
  }

  .n {
    color: var(--sub);
    font-weight: 400;
  }

  .box {
    border-radius: var(--radius-box);
    background: var(--solid);
    overflow: hidden;
    box-shadow: inset 0 0 0 1px var(--line);
  }

  .clear {
    margin: 40px 0;
    text-align: center;
    color: var(--sub);
  }
</style>
