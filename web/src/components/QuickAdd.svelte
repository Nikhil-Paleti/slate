<script lang="ts">
  // The quick-add box (C): one line that reads "!high #errand fri @home" as
  // it's typed, colouring each word it understood, with the issue's status,
  // priority, labels, due date and project under it. Enter creates it;
  // ⌘↵ creates it and keeps the box open for the next one.
  import { Badge, Button, Combobox, DateField, Dialog, PriorityIcon, StatusIcon, TextField } from 'mica';
  import { untrack } from 'svelte';
  import { createIssue, labelColor, parseQuickAdd, segments } from '../lib/quickadd';
  import type { Screen } from '../lib/screen.svelte';
  import type { IssueStatus, Priority } from '../lib/types';
  import { PRIORITY_NAMES, PRIORITY_ORDER, STATUS_NAMES, visible } from '../lib/view';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);

  let text = $state(untrack(() => screen.ui.adding ?? ''));
  let notes = $state('');
  // A board column's + says which status or priority to start with; read it once.
  const preset = untrack(() => screen.ui.addTo);
  untrack(() => (screen.ui.addTo = null));
  let status = $state<IssueStatus>(preset?.status ?? 'todo');
  let priority = $state<Priority | null>(preset?.priority ?? null);
  let chosenSpace = $state<string | null>(null);
  /** A due date or project picked below the title; '' picks none. Each wins over the text. */
  let chosenDue = $state<string | null>(null);
  let chosenProject = $state<string | null>(null);

  // Adding while looking at a project puts the issue in it, in its space.
  const viewProject = $derived.by(() => {
    const p = ui.project ? replica.projects.get(ui.project) : undefined;
    return p && !p.deleted ? p : null;
  });
  const spaceId = $derived(
    chosenSpace ?? viewProject?.space_id ?? (screen.space !== 'all' ? screen.space : null) ?? screen.spaces[0]?.id ?? null,
  );
  const space = $derived(screen.spaces.find((s) => s.id === spaceId));
  const labels = $derived(
    [...replica.labels.values()].filter((l) => !l.deleted && (l.space_id === null || l.space_id === spaceId)),
  );
  const projects = $derived(spaceId ? visible(replica.projects.values(), spaceId) : []);
  const parsed = $derived(parseQuickAdd(text, { labels, projects, today: screen.now }));
  const shownPriority = $derived<Priority>(priority ?? parsed.priority ?? 0);
  const project = $derived(
    chosenProject !== null
      ? (projects.find((p) => p.id === chosenProject) ?? null)
      : (parsed.project ?? (viewProject?.space_id === spaceId ? viewProject : null)),
  );
  const due = $derived(chosenDue !== null ? chosenDue || null : parsed.due);
  const projectOptions = $derived([{ value: '', label: 'No project' }, ...projects.map((p) => ({ value: p.id, label: p.name }))]);
  const nextNumber = $derived.by(() => {
    let n = 0;
    for (const i of replica.issues.values()) if (i.space_id === spaceId && i.number !== null) n = Math.max(n, i.number);
    return n + 1;
  });

  let input: HTMLInputElement | undefined = $state();
  let mirror: HTMLElement | undefined = $state();

  const STATUSES: IssueStatus[] = ['todo', 'in_progress', 'backlog'];
  const nextOf = <T,>(list: readonly T[], v: T) => list[(list.indexOf(v) + 1) % list.length]!;

  function nextSpace() {
    const list = screen.spaces;
    if (list.length < 2) return;
    chosenSpace = list[(list.findIndex((s) => s.id === spaceId) + 1) % list.length]!.id;
    chosenProject = null;
  }

  function close() {
    ui.adding = null;
  }

  /** Creates the issue; `again` keeps the box open, empty, for the next one. */
  function create(again = false) {
    if (!spaceId) return;
    const id = createIssue(
      replica,
      { ...parsed, project, due },
      { spaceId, status, priority, notes, projectId: project?.id ?? null },
    );
    if (!id) {
      input?.focus();
      return;
    }
    const title = parsed.title;
    ui.selected = id;
    ui.say(`Created “${title}”`, () => replica.edit('issue', id, { deleted: true }));
    if (!again) return close();
    text = '';
    notes = '';
    chosenDue = null;
    input?.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) create(true);
    else if (e.key === 'Enter' && e.target === input && !e.shiftKey && !e.altKey) create();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  const follow = () => {
    if (mirror && input) mirror.scrollLeft = input.scrollLeft;
  };
</script>

<Dialog
  bind:open={() => ui.adding !== null, (v) => !v && close()}
  title="New issue"
  headerless
  placement="top"
>
  <form
    onsubmit={(e) => {
      e.preventDefault();
      create();
    }}
  >
    <div class="crumb">
      <Button variant="ghost" size="sm" class="space" title="Change space" onclick={nextSpace}>{space?.name ?? 'No space yet'}</Button>
      <span aria-hidden="true">›</span> New issue
      {#if space}<span class="num">{space.key}-{nextNumber}</span>{/if}
    </div>

    <div class="field">
      <div class="mirror" aria-hidden="true" bind:this={mirror}>
        {#each segments(text, parsed.tokens) as seg, k (k)}<span class={seg.kind}>{seg.text}</span>{/each}
      </div>
      <!-- svelte-ignore a11y_autofocus -->
      <input
        bind:this={input}
        bind:value={text}
        oninput={follow}
        onscroll={follow}
        onkeyup={follow}
        aria-label="Title"
        placeholder="Issue title"
        autocomplete="off"
        spellcheck="false"
        autofocus
        {onkeydown}
      />
    </div>

    <TextField label="Notes" hideLabel multiline rows={2} placeholder="Notes (markdown)" bind:value={notes} {onkeydown} />

    <div class="chips">
      <Button size="sm" title="Status" onclick={() => (status = nextOf(STATUSES, status))}>
        {#snippet icon()}<StatusIcon {status} label="" />{/snippet}
        {STATUS_NAMES[status]}
      </Button>
      <Button size="sm" title="Priority" onclick={() => (priority = nextOf(PRIORITY_ORDER, shownPriority))}>
        {#snippet icon()}<PriorityIcon priority={shownPriority} label="" />{/snippet}
        {PRIORITY_NAMES[shownPriority]}
      </Button>
      {#each parsed.labels as label (label.id)}<Badge color={label.color || 'gray'}>{label.name}</Badge>{/each}
      {#each parsed.newLabels as name (name)}<Badge variant="outline" color={labelColor(name)}>+ {name}</Badge>{/each}
      <DateField label="Due date" size="sm" value={due ?? undefined} onchange={(v) => (chosenDue = v ?? '')} />
      <Combobox
        label="Project"
        size="sm"
        placeholder="No project"
        options={projectOptions}
        value={project?.id ?? ''}
        onchange={(v) => (chosenProject = v)}
      />
    </div>

    <div class="foot">
      <small class="hint">! priority · # label · @ project · a day or date for due</small>
      <Button onclick={close}>Cancel</Button>
      <Button type="submit" variant="primary" shortcut="↵" disabled={!parsed.title.trim() || !spaceId}>Create</Button>
    </div>
  </form>
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  .crumb {
    display: flex;
    align-items: center;
    gap: var(--mica-space-1);
    font: var(--mica-type-small);
    color: var(--mica-text-2);
  }

  .num {
    margin-left: auto;
  }

  /* The title is typed into a clear input over a mirror that colours each word quick-add understood. */
  .field {
    position: relative;
  }

  .field input,
  .mirror {
    font: var(--mica-type-h3);
    padding: var(--mica-space-1) 0;
    white-space: pre;
  }

  .field input {
    width: 100%;
    border: 0;
    background: transparent;
    color: transparent;
    caret-color: var(--mica-text);
    outline: none;
    position: relative;
  }

  .field input::placeholder {
    color: var(--mica-text-3);
  }

  .mirror {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    color: var(--mica-text);
  }

  .mirror .priority {
    color: var(--mica-warn-text);
  }

  .mirror .label {
    color: var(--mica-ok-text);
  }

  .mirror .due {
    color: var(--mica-accent-text);
  }

  .mirror .project {
    color: var(--mica-label-pink);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .foot {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .hint {
    flex: 1;
    color: var(--mica-text-2);
  }
</style>
