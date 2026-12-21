<script lang="ts">
  // Every project in the space as a row with how far along it is, open ones
  // grouped by interest with No interest last. A row opens the project's
  // tasks; New project adds one at the end, and each row's menu edits or
  // deletes it. Done and canceled projects fold away under Closed.
  import { keyHint } from '../lib/keyboard.svelte';
  import {
    Button,
    ConfirmDialog,
    Dialog,
    EmptyState,
    Icon,
    ListGroup,
    ListRow,
    Menu,
    PageHeader,
    Select,
    TextField,
    type MenuItem,
  } from 'mica';
  import {
    archiveProject,
    createProject,
    editProject,
    removeProject,
    restoreProject,
    setProjectStatus,
    unarchiveProject,
  } from '../lib/actions';
  import { closedStatus } from '../lib/archive';
  import { interestOptions, projectHue, projectsByInterest, setInterest } from '../lib/interests';
  import { CREATE_KEYS } from '../lib/palette';
  import type { Screen } from '../lib/screen.svelte';
  import ArchivedList from './ArchivedList.svelte';
  import { formatLength } from '../lib/time';
  import { PROJECT_STATUSES, isNote, type Project } from '../lib/types';
  import { PROJECT_STATUS_NAMES, firstLine, percent } from '../lib/view';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);
  const spaceId = $derived(screen.space !== 'all' ? screen.space : null);
  const uid = $props.id();

  let adding = $state(false);
  let name = $state('');
  /** The space a new project goes in when the page shows all spaces. */
  let chosenSpace = $state<string | undefined>();
  const addTo = $derived(spaceId ?? chosenSpace ?? screen.spaces[0]?.id);
  const spaceOptions = $derived(screen.spaces.map((s) => ({ value: s.id, label: s.name })));

  // New project from anywhere (the New menu, N then P, the palette) lands here.
  $effect(() => {
    if (ui.creating !== 'project') return;
    ui.creating = null;
    startAdding(ui.creatingIn);
  });

  const isClosed = (p: Project) => p.status === 'done' || p.status === 'canceled';
  const open = $derived(screen.projects.filter((p) => !isClosed(p)));
  const closed = $derived(screen.projects.filter(isClosed));
  /** Open projects by interest; one plain Open group when none has an interest. */
  const groups = $derived(projectsByInterest(open, replica.interests.values()));
  let hideClosed = $state(true);

  /** The project in Edit project, read fresh so each field shows what it saved. */
  let editingId = $state<string | null>(null);
  const editing = $derived(editingId ? (replica.projects.get(editingId) ?? null) : null);

  /** The interest a new project goes under: the one whose page asked for it, or none. */
  let newInterest = $state<string | null>(null);

  function startAdding(interestId: string | null = null) {
    name = '';
    newInterest = interestId;
    adding = true;
  }

  function add(e: SubmitEvent) {
    e.preventDefault();
    if (!addTo) return;
    const id = createProject(replica, addTo, name, screen.projects);
    if (id) {
      if (newInterest) replica.edit('project', id, { interest_id: newInterest });
      name = '';
      adding = false;
    }
  }

  function startEdit(p: Project) {
    editingId = p.id;
  }

  // Edit project saves each field as it changes, like Edit interest and the
  // habit panel; Done (or Enter) closes it. The description is edited in one
  // place, above the project's tasks.
  function saveName(value: string) {
    if (editing) editProject(replica, editing, value, editing.description);
  }

  function doneEditing(e: SubmitEvent) {
    e.preventDefault();
    const name = new FormData(e.currentTarget as HTMLFormElement).get('name');
    if (typeof name === 'string') saveName(name);
    editingId = null;
  }

  function remove(p: Project) {
    removeProject(replica, p);
    if (ui.project === p.id) ui.project = null;
    ui.say(`Deleted ${p.name}`, () => restoreProject(replica, p));
  }

  /** A project to archive that still has open tasks, waiting on Archive project in the dialog. */
  let archiving = $state<Project | null>(null);

  function archive(p: Project) {
    archiveProject(replica, p);
    if (ui.project === p.id) ui.project = null;
    ui.say(`Archived ${p.name}`, () => unarchiveProject(replica, p));
  }

  /** Archives at once, or asks first while open tasks would go with it. */
  function askArchive(p: Project) {
    const open = screen.allSpaceTasks.some((t) => t.project_id === p.id && !isNote(t) && !closedStatus(t.status));
    if (open) archiving = p;
    else archive(p);
  }

  const menuFor = (p: Project): MenuItem[] => [
    { label: 'Edit', onselect: () => startEdit(p) },
    { heading: 'Status' },
    ...PROJECT_STATUSES.map((s) => ({
      label: PROJECT_STATUS_NAMES[s],
      checked: p.status === s,
      radio: true,
      onselect: () => setProjectStatus(replica, p, s),
    })),
    { separator: true },
    p.archived_at != null
      ? { label: 'Unarchive', onselect: () => unarchiveProject(replica, p) }
      : { label: 'Archive', onselect: () => askArchive(p) },
    { label: 'Delete', danger: true, onselect: () => remove(p) },
  ];

  const spaceOf = (id: string | null) => screen.spaces.find((s) => s.id === id)?.name ?? '';
</script>

{#snippet newButton(variant: 'primary' | 'secondary')}
  <Button {variant} shortcut={keyHint(CREATE_KEYS.project.join(' '))} onclick={() => startAdding()}>New project</Button>
{/snippet}

{#snippet row(project: Project)}
  {@const p = screen.projectProgress.get(project.id) ?? { done: 0, total: 0 }}
  {@const tracked = screen.projectTimeOf(project)}
  <ListRow class="project" onclick={() => ui.showProject(project.id)} muted={isClosed(project)}>
    <!-- The project's folder in its hue, as in the sidebar: a 16px ring read as a spinner, and the words say how far along it is. -->
    {#snippet leading()}
      <span class="hue" style:color={projectHue(screen.session.replica, project)}><Icon name="projects" size="lg" /></span>
    {/snippet}
    <span class="name">{project.name}</span>
    {#snippet description()}
      {#if project.status !== 'active'}<span class="status">{PROJECT_STATUS_NAMES[project.status]}</span> ·{/if}
      {#if screen.space === 'all'}{spaceOf(project.space_id)} ·{/if}
      <span class="nums">
        {#if p.total}{percent(p)}% · {p.done} of {p.total} done{:else}No tasks yet{/if}{#if tracked > 0}{' · '}{formatLength(
            tracked,
          )} tracked{/if}
      </span>
      <!-- After the numbers, so a narrow row cuts the description, not how far along it is. -->
      {#if project.description}· <span class="desc">{firstLine(project.description)}</span>{/if}
    {/snippet}
    {#snippet end()}
      <Menu label="Actions for {project.name}" items={menuFor(project)} align="end">
        {#snippet trigger(props)}
          <Button {...props as object} variant="ghost" size="sm" label="More for {project.name}">
            {#snippet icon()}<Icon name="more" />{/snippet}
          </Button>
        {/snippet}
      </Menu>
    {/snippet}
  </ListRow>
{/snippet}

<main class="projects">
  <PageHeader title="Projects" breadcrumb={[{ label: screen.spaceName }]}>
    {#snippet actions()}
      {#if screen.spaces.length}{@render newButton('secondary')}{/if}
    {/snippet}
  </PageHeader>

  {#if !screen.projects.length}
    <EmptyState title="No projects yet" description="A project gathers the tasks for one goal and shows how far along it is.">
      {#snippet action()}
        {#if screen.spaces.length}{@render newButton('primary')}{/if}
      {/snippet}
    </EmptyState>
  {:else}
    {#if open.length}
      {#each groups as group (group.interest?.id ?? '')}
        <ListGroup
          title={group.interest ? group.interest.name : groups.length > 1 ? 'No interest' : 'Open'}
          count={group.projects.length}
          collapsible={false}
        >
          {#each group.projects as project (project.id)}{@render row(project)}{/each}
        </ListGroup>
      {/each}
    {:else}
      <EmptyState variant="inline" title="Every project here is closed" />
    {/if}
    {#if closed.length}
      <ListGroup title="Closed" count={closed.length} bind:collapsed={hideClosed}>
        {#each closed as project (project.id)}{@render row(project)}{/each}
      </ListGroup>
    {/if}
  {/if}
  <ArchivedList {screen} projects={screen.archivedProjects} />
</main>

<ConfirmDialog
  bind:open={() => archiving !== null, (v) => !v && (archiving = null)}
  title="Archive {archiving?.name ?? 'project'}?"
  description="Its open tasks leave your lists with it. Unarchive brings them all back."
  confirm="Archive project"
  onconfirm={() => {
    if (archiving) archive(archiving);
    archiving = null;
  }}
/>

<Dialog bind:open={adding} title="New project" size="sm">
  <form id="{uid}-new" class="fields" onsubmit={add}>
    <TextField label="Project name" bind:value={name} placeholder="Website redesign" autofocus />
    {#if !spaceId}
      <Select label="Space" options={spaceOptions} value={addTo} onchange={(v) => (chosenSpace = v)} />
    {/if}
    <Select
      label="Interest"
      showLabel
      options={interestOptions(replica.interests.values(), newInterest)}
      value={newInterest}
      onchange={(v) => (newInterest = v)}
    />
  </form>
  {#snippet footer()}
    <Button onclick={() => (adding = false)}>Cancel</Button>
    <Button variant="primary" type="submit" form="{uid}-new" disabled={!name.trim()}>Create project</Button>
  {/snippet}
</Dialog>

<Dialog bind:open={() => editing !== null, (v) => !v && (editingId = null)} title="Edit {editing?.name ?? 'project'}">
  {#if editing}
    <form id="{uid}-edit" class="fields edit" onsubmit={doneEditing}>
      <TextField
        label="Project name"
        name="name"
        value={editing.name}
        autofocus
        onchange={(e: Event & { currentTarget: HTMLInputElement }) => saveName(e.currentTarget.value)}
      />
      <Select
        label="Interest"
        showLabel
        options={interestOptions(replica.interests.values(), editing.interest_id)}
        value={editing.interest_id}
        onchange={(v) => editing && setInterest(replica, 'project', editing, v)}
      />
    </form>
  {/if}
  {#snippet footer()}
    <Button variant="primary" type="submit" form="{uid}-edit">Done</Button>
  {/snippet}
</Dialog>

<style>
  .hue {
    display: inline-flex;
  }

  .projects {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    position: relative;
    overflow-y: auto;
    padding-bottom: var(--page-end, 0);
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
  }
</style>
