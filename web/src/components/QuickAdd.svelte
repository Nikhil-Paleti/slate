<script lang="ts">
  // The quick-add box (C): one line that reads "!high #errand fri @home" as
  // it's typed, colouring each word it understood, with chips that show
  // what the issue will get. Enter or ⌘↵ creates it.
  import { untrack } from 'svelte';
  import { createIssue, dayName, labelColor, parseQuickAdd, segments } from '../lib/quickadd';
  import type { Screen } from '../lib/screen.svelte';
  import type { IssueStatus, Priority } from '../lib/types';
  import { PRIORITY_NAMES, PRIORITY_ORDER, STATUS_NAMES, projectColor, visible } from '../lib/view';
  import LabelChip from './LabelChip.svelte';
  import PriorityIcon from './icons/PriorityIcon.svelte';
  import StatusIcon from './icons/StatusIcon.svelte';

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
  const project = $derived(parsed.project ?? (viewProject?.space_id === spaceId ? viewProject : null));
  const nextNumber = $derived.by(() => {
    let n = 0;
    for (const i of replica.issues.values()) if (i.space_id === spaceId && i.number !== null) n = Math.max(n, i.number);
    return n + 1;
  });

  let input: HTMLInputElement | undefined = $state();
  let mirror: HTMLElement | undefined = $state();
  $effect(() => input?.focus());

  const STATUSES: IssueStatus[] = ['todo', 'in_progress', 'backlog'];
  const nextOf = <T,>(list: readonly T[], v: T) => list[(list.indexOf(v) + 1) % list.length]!;

  function nextSpace() {
    const list = screen.spaces;
    if (list.length < 2) return;
    chosenSpace = list[(list.findIndex((s) => s.id === spaceId) + 1) % list.length]!.id;
  }

  function close() {
    ui.adding = null;
  }

  function create() {
    if (!spaceId) return;
    const id = createIssue(replica, parsed, { spaceId, status, priority, notes, projectId: project?.id ?? null });
    if (!id) {
      input?.focus();
      return;
    }
    const title = parsed.title;
    close();
    ui.selected = id;
    ui.say(`Created “${title}”`, () => replica.edit('issue', id, { deleted: true }));
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') close();
    else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) create();
    else if (e.key === 'Enter' && e.target === input && !e.shiftKey && !e.altKey) create();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  const follow = () => {
    if (mirror && input) mirror.scrollLeft = input.scrollLeft;
  };
</script>

<div class="back" role="presentation" onclick={close}></div>
<div class="add glass" role="dialog" aria-label="New issue" tabindex="-1" {onkeydown}>
  <form
    onsubmit={(e) => {
      e.preventDefault();
      create();
    }}
  >
    <div class="crumb">
      <button type="button" class="space" onclick={nextSpace} title="Change space">{space?.name ?? 'No space yet'}</button>
      <span aria-hidden="true">›</span> New issue
      {#if space}<span class="num">{space.key}-{nextNumber}</span>{/if}
    </div>

    <div class="field">
      <div class="mirror" aria-hidden="true" bind:this={mirror}>
        {#each segments(text, parsed.tokens) as seg, k (k)}<span class={seg.kind}>{seg.text}</span>{/each}
      </div>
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
      />
    </div>

    <textarea bind:value={notes} aria-label="Notes" placeholder="Notes (markdown)" rows="2"></textarea>

    <div class="chips">
      <button type="button" class="chip" onclick={() => (status = nextOf(STATUSES, status))} title="Status">
        <StatusIcon {status} />{STATUS_NAMES[status]}
      </button>
      <button type="button" class="chip" onclick={() => (priority = nextOf(PRIORITY_ORDER, shownPriority))} title="Priority">
        <PriorityIcon priority={shownPriority} />{PRIORITY_NAMES[shownPriority]}
      </button>
      {#each parsed.labels as label (label.id)}<LabelChip {label} />{/each}
      {#each parsed.newLabels as name (name)}
        <span class="new" style:--c={labelColor(name)} title="New label">+ {name}</span>
      {/each}
      {#if parsed.due}<span class="chip due">{dayName(parsed.due)}</span>{/if}
      {#if project}
        <span class="chip project" style:--c={projectColor(project.id)}>{project.name}</span>
      {/if}
    </div>

    <div class="foot">
      <span class="hint">! priority · # label · @ project · a day or date for due</span>
      <button type="button" class="cancel" onclick={close}>Cancel</button>
      <button type="submit" class="go" disabled={!parsed.title.trim() || !spaceId}>Create <span class="kbd">⌘↵</span></button>
    </div>
  </form>
</div>

<style>
  .back {
    position: fixed;
    inset: 0;
    background: var(--mica-scrim);
    z-index: 20;
  }

  .add {
    position: fixed;
    top: 16%;
    left: 50%;
    transform: translateX(-50%);
    width: min(620px, calc(100vw - 24px));
    padding: 14px 16px 12px;
    border-radius: var(--mica-radius-2xl);
    z-index: 21;
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .crumb {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
  }

  .space {
    padding: 2px 8px;
    border-radius: var(--mica-radius-sm);
    background: var(--mica-gray-3);
    font-weight: 500;
    color: var(--mica-text);
  }

  .num {
    margin-left: auto;
    opacity: 0.6;
  }

  .field {
    position: relative;
  }

  .field input,
  .mirror {
    font: 500 var(--mica-font-size-2xl) / 1.3 var(--mica-font-sans);
    padding: 4px 0;
    white-space: pre;
    letter-spacing: normal;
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
    color: var(--mica-text-2);
    opacity: 0.6;
  }

  .mirror {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
    color: var(--mica-text);
  }

  .mirror .priority {
    color: var(--mica-warn);
  }

  .mirror .label {
    color: var(--mica-ok);
  }

  .mirror .due {
    color: var(--mica-accent);
  }

  .mirror .project {
    color: var(--mica-label-pink);
  }

  textarea {
    border: 0;
    background: transparent;
    resize: none;
    font: var(--mica-font-size-md) / 1.45 var(--mica-font-sans);
    color: var(--mica-text);
    outline: none;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 9px;
    border-radius: 999px;
    font-size: var(--mica-font-size-sm);
    background: var(--mica-gray-3);
    color: var(--mica-text);
  }

  .chip.due {
    color: var(--mica-accent);
  }

  .chip.project {
    color: var(--c);
  }

  .new {
    padding: 1px 8px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 500;
    color: var(--c);
    border: 1px dashed currentColor;
  }

  .foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--mica-line);
  }

  .hint {
    flex: 1;
    font-size: var(--mica-font-size-xs);
    color: var(--mica-text-2);
  }

  .cancel,
  .go {
    padding: 6px 12px;
    border-radius: var(--mica-radius-md);
    font-size: var(--mica-font-size-sm);
    font-weight: 500;
  }

  .go {
    display: inline-flex;
    gap: 8px;
    align-items: center;
    background: var(--mica-accent);
    color: var(--mica-on-accent);
  }

  .go .kbd {
    background: color-mix(in srgb, var(--mica-on-accent) 20%, transparent);
    color: inherit;
  }

  .go:disabled {
    opacity: 0.45;
  }
</style>
