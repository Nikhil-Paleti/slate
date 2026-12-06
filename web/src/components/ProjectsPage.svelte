<script lang="ts">
  // Every project in the space as a card with how far along it is. A card
  // opens the project's issues; New project adds one at the end.
  import { createProject, setProjectStatus } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import { formatLength } from '../lib/time';
  import { PROJECT_STATUSES, type ProjectStatus } from '../lib/types';
  import { PROJECT_STATUS_NAMES, firstLine, percent, projectColor } from '../lib/view';
  import ProgressRing from './icons/ProgressRing.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);
  const spaceId = $derived(screen.space !== 'all' ? screen.space : null);

  let adding = $state(false);
  let name = $state('');

  function add(e: SubmitEvent) {
    e.preventDefault();
    if (!spaceId) return;
    const id = createProject(replica, spaceId, name, screen.projects);
    if (id) {
      name = '';
      adding = false;
    }
  }

  const spaceOf = (id: string | null) => screen.spaces.find((s) => s.id === id)?.name ?? '';
</script>

<main class="projects">
  <header>
    <h1><span class="crumb">{screen.spaceName} ›</span> Projects</h1>
    {#if spaceId}
      <button type="button" class="new" onclick={() => (adding = true)}>New project</button>
    {/if}
  </header>

  {#if adding}
    <form class="add" onsubmit={add}>
      <!-- svelte-ignore a11y_autofocus -->
      <input
        bind:value={name}
        aria-label="Project name"
        placeholder="Project name"
        autofocus
        onkeydown={(e) => {
          if (e.key === 'Escape') {
            e.stopPropagation();
            adding = false;
          }
        }}
      />
      <button type="submit" disabled={!name.trim()}>Add</button>
      <button type="button" class="cancel" onclick={() => (adding = false)}>Cancel</button>
    </form>
  {/if}

  <div class="grid">
    {#each screen.projects as project (project.id)}
      {@const p = screen.projectProgress.get(project.id) ?? { done: 0, total: 0 }}
      {@const pct = percent(p)}
      <article class="card" style:--c={projectColor(project.id)} style:--p={pct}>
        <button type="button" class="open" onclick={() => ui.showProject(project.id)}>
          <span class="name"><ProgressRing done={p.done} total={p.total} size={16} />{project.name}</span>
          {#if screen.space === 'all'}<span class="space">{spaceOf(project.space_id)}</span>{/if}
          {#if project.description}<span class="desc">{firstLine(project.description)}</span>{/if}
          <span class="bar" aria-hidden="true"><span></span></span>
          <span class="nums">
            <strong>{pct}%</strong>
            {p.total ? `${p.done} of ${p.total} done` : 'No issues yet'}
            {#if screen.projectTimeOf(project) > 0}
              <span class="time">· {formatLength(screen.projectTimeOf(project))} tracked</span>
            {/if}
          </span>
        </button>
        <select
          aria-label="Status of {project.name}"
          value={project.status}
          onchange={(e) => setProjectStatus(replica, project, e.currentTarget.value as ProjectStatus)}
        >
          {#each PROJECT_STATUSES as s (s)}<option value={s}>{PROJECT_STATUS_NAMES[s]}</option>{/each}
        </select>
      </article>
    {:else}
      <p class="empty">
        {spaceId ? 'No projects here yet.' : 'No projects yet. Pick a space to add one.'}
      </p>
    {/each}
  </div>
</main>

<style>
  .projects {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow-y: auto;
  }

  header {
    display: flex;
    align-items: center;
    gap: var(--gap);
    padding: 16px 20px 10px;
  }

  h1 {
    flex: 1;
    font-size: var(--text-lg);
    font-weight: 600;
  }

  .crumb {
    color: var(--sub);
    font-weight: 500;
  }

  .new,
  .add button {
    padding: 5px 12px;
    border-radius: var(--radius);
    font-size: var(--text-sm);
    font-weight: 500;
    background: var(--blue);
    color: var(--on-accent);
  }

  .add {
    display: flex;
    gap: 8px;
    padding: 0 20px 10px;
  }

  .add input {
    flex: 1;
    padding: 6px 10px;
    border-radius: var(--radius);
    border: 1px solid var(--line);
    background: var(--solid);
    color: var(--ink);
    font: var(--text) var(--font);
  }

  .add button:disabled {
    opacity: 0.45;
  }

  .add .cancel {
    background: var(--fill);
    color: var(--ink);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 12px;
    padding: 4px 20px 20px;
  }

  .card {
    position: relative;
    border-radius: var(--radius-box);
    background: var(--solid);
    box-shadow: inset 0 0 0 1px var(--line);
  }

  .open {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
    padding: 14px 14px 12px;
    text-align: left;
    color: var(--ink);
    border-radius: inherit;
  }

  .open:hover {
    background: var(--fill);
  }

  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-right: 84px;
    font-weight: 600;
    color: var(--c);
  }

  .space,
  .desc {
    font-size: var(--text-sm);
    color: var(--sub);
  }

  .desc {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bar {
    height: 5px;
    border-radius: 3px;
    background: var(--fill);
    overflow: hidden;
  }

  .bar span {
    display: block;
    height: 100%;
    width: calc(var(--p) * 1%);
    background: var(--c);
    border-radius: inherit;
  }

  .nums {
    display: flex;
    gap: 8px;
    font-size: var(--text-sm);
    color: var(--sub);
  }

  .nums strong {
    color: var(--ink);
  }

  select {
    position: absolute;
    top: 11px;
    right: 10px;
    max-width: 80px;
    padding: 2px 4px;
    border-radius: var(--radius-sm);
    border: 0;
    background: var(--fill);
    color: var(--sub);
    font: var(--text-xs) var(--font);
  }

  .empty {
    color: var(--sub);
    font-size: var(--text-sm);
  }
</style>
