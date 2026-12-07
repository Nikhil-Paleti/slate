<script lang="ts">
  // Every project in the space as a card with how far along it is. A card
  // opens the project's issues; New project adds one at the end, and each
  // card's menu edits or deletes it. Done and canceled projects fold away
  // under Closed.
  import { Button, Menu, Select, TextField, type MenuItem } from 'mica';
  import { createProject, editProject, removeProject, restoreProject, setProjectStatus } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import { formatLength } from '../lib/time';
  import { PROJECT_STATUSES, type Project } from '../lib/types';
  import { PROJECT_STATUS_NAMES, firstLine, percent, projectColor } from '../lib/view';
  import ProgressRing from './icons/ProgressRing.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);
  const spaceId = $derived(screen.space !== 'all' ? screen.space : null);

  let adding = $state(false);
  let name = $state('');
  /** The space a new project goes in when the page shows all spaces. */
  let chosenSpace = $state<string | undefined>();
  const addTo = $derived(spaceId ?? chosenSpace ?? screen.spaces[0]?.id);
  const spaceOptions = $derived(screen.spaces.map((s) => ({ value: s.id, label: s.name })));

  const isClosed = (p: Project) => p.status === 'done' || p.status === 'canceled';
  const open = $derived(screen.projects.filter((p) => !isClosed(p)));
  const closed = $derived(screen.projects.filter(isClosed));
  let showClosed = $state(false);

  let editing = $state<string | null>(null);
  let editName = $state('');
  let editDescription = $state('');

  function add(e: SubmitEvent) {
    e.preventDefault();
    if (!addTo) return;
    const id = createProject(replica, addTo, name, screen.projects);
    if (id) {
      name = '';
      adding = false;
    }
  }

  function startEdit(p: Project) {
    editing = p.id;
    editName = p.name;
    editDescription = p.description;
  }

  function saveEdit(e: SubmitEvent, p: Project) {
    e.preventDefault();
    editProject(replica, p, editName, editDescription);
    editing = null;
  }

  function remove(p: Project) {
    removeProject(replica, p);
    if (ui.project === p.id) ui.project = null;
    ui.say(`Deleted ${p.name}`, () => restoreProject(replica, p));
  }

  const menuFor = (p: Project): MenuItem[] => [
    { label: 'Edit', onselect: () => startEdit(p) },
    { separator: true },
    { label: 'Delete', danger: true, onselect: () => remove(p) },
  ];

  const statusOptions = PROJECT_STATUSES.map((s) => ({ value: s, label: PROJECT_STATUS_NAMES[s] }));

  const spaceOf = (id: string | null) => screen.spaces.find((s) => s.id === id)?.name ?? '';
</script>

{#snippet card(project: Project)}
  {@const p = screen.projectProgress.get(project.id) ?? { done: 0, total: 0 }}
  {@const pct = percent(p)}
  <article class="card" style:--c={projectColor(project.id)} style:--p={pct}>
    {#if editing === project.id}
      <form class="edit" onsubmit={(e) => saveEdit(e, project)}>
        <TextField label="Project name" hideLabel size="sm" bind:value={editName} autofocus />
        <TextField
          label="Description"
          hideLabel
          size="sm"
          multiline
          bind:value={editDescription}
          placeholder="What it's for, in Markdown"
          rows={3}
        />
        <div class="buttons">
          <Button size="sm" onclick={() => (editing = null)}>Cancel</Button>
          <Button variant="primary" size="sm" type="submit" disabled={!editName.trim()}>Save</Button>
        </div>
      </form>
    {:else}
      <button type="button" class="open" onclick={() => ui.showProject(project.id)}>
        <span class="name"><ProgressRing done={p.done} total={p.total} size={16} />{project.name}</span>
        {#if screen.space === 'all'}<span class="space">{spaceOf(project.space_id)}</span>{/if}
        {#if project.description}<span class="desc">{firstLine(project.description)}</span>{/if}
        {#if p.total}
          <span class="bar" aria-hidden="true"><span></span></span>
        {/if}
        <span class="nums">
          {#if p.total}<strong>{pct}%</strong> {p.done} of {p.total} done{:else}No issues yet{/if}
          {#if screen.projectTimeOf(project) > 0}
            <span class="time">· {formatLength(screen.projectTimeOf(project))} tracked</span>
          {/if}
        </span>
      </button>
      <div class="status">
        <Select
          size="sm"
          label="Status of {project.name}"
          options={statusOptions}
          value={project.status}
          onchange={(v) => setProjectStatus(replica, project, v)}
        />
        <Menu label="Actions for {project.name}" items={menuFor(project)} align="end">
          {#snippet trigger(props)}
            <Button {...props as object} variant="ghost" size="sm" label="More for {project.name}">
              {#snippet icon()}
                <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
                  <circle cx="5" cy="12" r="1.8" /><circle cx="12" cy="12" r="1.8" /><circle cx="19" cy="12" r="1.8" />
                </svg>
              {/snippet}
            </Button>
          {/snippet}
        </Menu>
      </div>
    {/if}
  </article>
{/snippet}

<main class="projects">
  <header>
    <h1><span class="crumb">{screen.spaceName} ›</span> Projects</h1>
    {#if screen.spaces.length}
      <Button variant="primary" size="sm" onclick={() => (adding = true)}>New project</Button>
    {/if}
  </header>

  {#if adding}
    <form class="add" onsubmit={add}>
      <TextField
        class="grow"
        label="Project name"
        hideLabel
        size="sm"
        bind:value={name}
        placeholder="Project name"
        autofocus
        onkeydown={(e: KeyboardEvent) => {
          if (e.key === 'Escape') {
            e.stopPropagation();
            adding = false;
          }
        }}
      />
      {#if !spaceId}
        <Select label="Space" options={spaceOptions} value={addTo} onchange={(v) => (chosenSpace = v)} />
      {/if}
      <Button size="sm" onclick={() => (adding = false)}>Cancel</Button>
      <Button variant="primary" size="sm" type="submit" disabled={!name.trim()}>Add</Button>
    </form>
  {/if}

  <div class="grid">
    {#each open as project (project.id)}
      {@render card(project)}
    {:else}
      <p class="empty">
        {closed.length ? 'Every project here is closed.' : 'No projects yet. Add one with New project.'}
      </p>
    {/each}
  </div>

  {#if closed.length}
    <Button class="fold" variant="ghost" size="sm" aria-expanded={showClosed} onclick={() => (showClosed = !showClosed)}>
      {showClosed ? 'Hide' : 'Show'} closed ({closed.length})
    </Button>
    {#if showClosed}
      <div class="grid">
        {#each closed as project (project.id)}{@render card(project)}{/each}
      </div>
    {/if}
  {/if}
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
    gap: var(--mica-space-3);
    padding: 16px 20px 10px;
  }

  h1 {
    flex: 1;
    font-size: var(--mica-font-size-lg);
    font-weight: 600;
  }

  .crumb {
    color: var(--mica-text-2);
    font-weight: 500;
  }

  .add {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 20px 10px;
  }

  .add > :global(.grow) {
    flex: 1;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 12px;
    padding: 4px 20px 20px;
  }

  .card {
    position: relative;
    border-radius: var(--mica-radius-xl);
    background: var(--mica-raised);
    box-shadow: inset 0 0 0 1px var(--mica-line);
  }

  .open {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
    padding: 14px 14px 12px;
    text-align: left;
    color: var(--mica-text);
    border-radius: inherit;
  }

  .open:hover {
    background: var(--mica-gray-3);
  }

  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-right: 140px;
    font-weight: 600;
    color: var(--c);
  }

  .space,
  .desc {
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
  }

  .desc {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bar {
    height: 5px;
    border-radius: 3px;
    background: var(--mica-gray-3);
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
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
  }

  .nums strong {
    color: var(--mica-text);
  }

  .empty {
    color: var(--mica-text-2);
    font-size: var(--mica-font-size-sm);
  }

  .status {
    position: absolute;
    top: var(--mica-space-2);
    right: var(--mica-space-2);
    display: flex;
    align-items: center;
    gap: var(--mica-space-1);
  }

  .projects > :global(.fold) {
    align-self: flex-start;
    margin: 0 20px 8px;
  }

  .edit {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
    padding: var(--mica-space-3);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--mica-space-2);
  }

</style>
