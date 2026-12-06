<script lang="ts">
  // The panel on the right that opens an issue, with the list still behind
  // it. A solid mica Panel, so nothing behind it shows through. Every
  // property edits in place and syncs as it changes.
  import { Panel, Select } from 'mica';
  import * as act from '../lib/actions';
  import { renderMarkdown } from '../lib/markdown';
  import type { Screen } from '../lib/screen.svelte';
  import { ISSUE_STATUSES, type Issue } from '../lib/types';
  import {
    PRIORITY_NAMES,
    PRIORITY_ORDER,
    STATUS_NAMES,
    ago,
    describeAgentEdit,
    dueLabel,
    isClosed,
  } from '../lib/view';
  import Checklist from './Checklist.svelte';
  import LabelChip from './LabelChip.svelte';
  import PriorityIcon from './icons/PriorityIcon.svelte';
  import Sparkle from './icons/Sparkle.svelte';
  import StatusIcon from './icons/StatusIcon.svelte';
  import TimeTracker from './TimeTracker.svelte';

  let { screen, issue }: { screen: Screen; issue: Issue } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);

  const key = $derived(screen.key(issue));
  const project = $derived(screen.projectOf(issue));
  const parent = $derived(issue.parent_id ? replica.issues.get(issue.parent_id) : undefined);
  const children = $derived(screen.childrenOf(issue));
  const progress = $derived(screen.progressOf(issue));
  const marks = $derived(screen.marks.get(issue.id) ?? []);
  const labels = $derived(screen.labelsFor(issue));
  const html = $derived(renderMarkdown(issue.description));

  const statusOptions = ISSUE_STATUSES.map((s) => ({ value: s, label: STATUS_NAMES[s] }));
  const priorityOptions = PRIORITY_ORDER.map((p) => ({ value: p, label: PRIORITY_NAMES[p] }));
  const spaceOptions = $derived(screen.spaces.map((s) => ({ value: s.id, label: s.name })));
  const projectOptions = $derived([
    { value: null as string | null, label: 'None' },
    ...screen.projectsFor(issue).map((p) => ({ value: p.id as string | null, label: p.name })),
  ]);

  let editingDescription = $state(false);
  let draft = $state('');
  let newChild = $state('');
  let copied = $state(false);
  let labelsOpen = $state(false);
  let panel: HTMLElement | undefined = $state();

  // Focus the panel when it opens so Escape and the screen reader land here.
  $effect(() => {
    void issue.id;
    editingDescription = false;
    labelsOpen = false;
    panel?.focus({ preventScroll: true });
  });

  function close() {
    ui.open = null;
  }

  function editDescription() {
    draft = issue.description;
    editingDescription = true;
  }

  function saveDescription() {
    act.describe(replica, issue, draft);
    editingDescription = false;
  }

  async function copyLink() {
    await navigator.clipboard?.writeText(`${location.origin}/i/${key}`);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }

  function addChild(e: SubmitEvent) {
    e.preventDefault();
    if (act.addSubIssue(replica, issue, newChild)) newChild = '';
  }

  function remove() {
    const it = issue;
    act.remove(replica, it);
    close();
    ui.say(`Deleted ${key}`, () => act.restore(replica, it));
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      const t = e.target as HTMLElement;
      if (t.matches('input, textarea')) t.blur();
      else close();
      e.stopPropagation();
      e.preventDefault();
    } else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && editingDescription) {
      saveDescription();
      e.preventDefault();
    }
  }
</script>

<div class="scrim" role="presentation" onclick={close}></div>

<div
  class="sheet"
  role="dialog"
  aria-label="{key} {issue.title}"
  tabindex="-1"
  bind:this={panel}
  {onkeydown}
>
  <Panel element="div" padded={false} onclose={close} closeLabel="Close">
    {#snippet header()}
      <StatusIcon status={issue.status} />
      <span class="id mono">{key}</span>
      {#if project}<span class="where">· {project.name}</span>{/if}
    {/snippet}
    {#snippet actions()}
      <button type="button" class="pill" onclick={copyLink}>{copied ? 'Copied' : 'Copy link'}</button>
      <span class="kbd" aria-hidden="true">esc</span>
    {/snippet}

    <div class="body">
      {#if parent}
        <button type="button" class="parent" onclick={() => (ui.open = parent.id)}>
          <StatusIcon status={parent.status} />
          <span class="mono">{screen.key(parent)}</span>
          {parent.title}
        </button>
      {/if}

      <textarea
        class="title"
        rows="1"
        aria-label="Title"
        value={issue.title}
        onchange={(e) => act.rename(replica, issue, e.currentTarget.value)}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            e.currentTarget.blur();
          }
        }}
      ></textarea>

      <div class="props">
        <label for="p-status">Status</label>
      <div class="field">
        <Select
          id="p-status"
          size="sm"
          label="Status"
          options={statusOptions}
          value={issue.status}
          onchange={(v) => act.setStatus(replica, issue, v)}
        >
          {#snippet icon(o)}<StatusIcon status={o.value} />{/snippet}
        </Select>
      </div>

      <label for="p-priority">Priority</label>
      <div class="field">
        <Select
          id="p-priority"
          size="sm"
          label="Priority"
          options={priorityOptions}
          value={issue.priority}
          onchange={(v) => act.setPriority(replica, issue, v)}
        >
          {#snippet icon(o)}<PriorityIcon priority={o.value} />{/snippet}
        </Select>
      </div>

      <span class="label">Labels</span>
        <div class="field wrap">
          {#each screen.labelsOf(issue) as label (label.id)}<LabelChip {label} />{/each}
          {#if labels.length}
            <button type="button" class="add" aria-expanded={labelsOpen} onclick={() => (labelsOpen = !labelsOpen)}>
              {issue.labels.length ? 'Edit' : 'Add'}
            </button>
          {:else}
            <span class="none">No labels yet</span>
          {/if}
        </div>
        {#if labelsOpen}
          <div class="labels" role="group" aria-label="Labels">
            {#each labels as label (label.id)}
              <label class="pick">
                <input
                  type="checkbox"
                  checked={issue.labels.includes(label.id)}
                  onchange={() => act.toggleLabel(replica, issue, label.id)}
                />
                <LabelChip {label} />
              </label>
            {/each}
          </div>
        {/if}

        <label for="p-due">Due</label>
        <div class="field">
          <input
            id="p-due"
            type="date"
            value={issue.due ?? ''}
            class:overdue={dueLabel(issue, screen.now)?.urgent}
            onchange={(e) => act.setDue(replica, issue, e.currentTarget.value || null)}
          />
          {#if issue.due}
            <button type="button" class="clear" aria-label="Clear due date" onclick={() => act.setDue(replica, issue, null)}>×</button>
          {/if}
        </div>

        <label for="p-space">Space</label>
      <div class="field">
        <Select
          id="p-space"
          size="sm"
          label="Space"
          options={spaceOptions}
          value={issue.space_id ?? undefined}
          onchange={(v) => act.moveToSpace(replica, issue, v)}
        />
      </div>

      <label for="p-project">Project</label>
      <div class="field">
        <Select
          id="p-project"
          size="sm"
          label="Project"
          searchable={projectOptions.length > 8}
          options={projectOptions}
          value={project?.id ?? null}
          onchange={(v) => act.setProject(replica, issue, v)}
        />
      </div>
    </div>

    <div class="description">
        {#if editingDescription}
          <!-- svelte-ignore a11y_autofocus -->
          <textarea
            class="md-edit"
            aria-label="Description"
            bind:value={draft}
            onblur={saveDescription}
            placeholder="Notes, in Markdown"
            autofocus
          ></textarea>
          <span class="hint">Markdown · <span class="kbd">⌘↵</span> save</span>
        {:else if issue.description.trim()}
          <!-- Safe: renderMarkdown escapes everything and adds only its own tags. -->
          <div class="md">{@html html}</div>
          <button type="button" class="link" onclick={editDescription}>Edit description</button>
        {:else}
          <button type="button" class="link" onclick={editDescription}>Add a description…</button>
        {/if}
      </div>

      <Checklist {screen} {issue} />

      <TimeTracker {screen} {issue} />

      {#if !issue.parent_id}
        <div class="subs">
          <div class="subhead">
            Sub-issues
            {#if progress}
              <span class="bar" role="img" aria-label="{progress.done} of {progress.total} done">
                <span style:width="{(progress.done / progress.total) * 100}%"></span>
              </span>
              <span class="of">{progress.done} of {progress.total}</span>
            {/if}
          </div>
          <div class="box">
            {#each children as kid (kid.id)}
              <div class="kid" class:closed={isClosed(kid)}>
                <button
                  type="button"
                  class="tick"
                  aria-label={kid.status === 'done' ? 'Mark not done' : 'Mark done'}
                  onclick={() => act.setStatus(replica, kid, kid.status === 'done' ? 'todo' : 'done')}
                >
                  <StatusIcon status={kid.status} />
                </button>
                <button type="button" class="kidopen" onclick={() => (ui.open = kid.id)}>
                  <span class="id mono">{screen.key(kid)}</span>
                  <span class="kt">{kid.title}</span>
                  {#if screen.markOf(kid)}<span class="agent">{screen.markOf(kid)!.agent}</span>{/if}
                </button>
              </div>
            {/each}
            <form class="kid new" onsubmit={addChild}>
              <span class="plus" aria-hidden="true">+</span>
              <input aria-label="New sub-issue" placeholder="Add a sub-issue" bind:value={newChild} />
            </form>
          </div>
        </div>
      {/if}

      <div class="history">
        <div class="subhead">History</div>
        {#each marks as m (m.key)}
          <div class="event agent">
            <span class="avatar"><Sparkle size={11} /></span>
            <div class="what">
              <b>{m.agent}</b> <span class="sub">agent · {ago(m.at, screen.now.getTime())} ago</span>
              <div>{describeAgentEdit(m)}</div>
            </div>
            <button type="button" class="pill" onclick={() => replica.dismissAgentEdit(m.key)}>Keep</button>
            <button type="button" class="pill undo" onclick={() => replica.undoAgentEdit(m.key)}>Undo</button>
          </div>
        {/each}
        {#if issue.updated > issue.created}
          <div class="event"><span class="dot"></span>Last changed {ago(issue.updated, screen.now.getTime())} ago</div>
        {/if}
        <div class="event"><span class="dot"></span>Created {new Date(issue.created).toLocaleDateString()}</div>
      </div>

      <button type="button" class="delete" onclick={remove}>Delete issue</button>
    </div>
  </Panel>
</div>

<style>
  .scrim {
    position: absolute;
    inset: 0;
    background: var(--mica-scrim);
    z-index: var(--mica-z-panel);
  }

  /* Places the panel; mica's Panel draws the solid surface, the header and
     the close button. */
  .sheet {
    position: absolute;
    top: calc(var(--mica-space-3) + env(safe-area-inset-top));
    right: calc(var(--mica-space-3) + env(safe-area-inset-right));
    bottom: calc(var(--mica-space-3) + env(safe-area-inset-bottom));
    width: min(var(--panel-width), calc(100% - 2 * var(--mica-space-3)));
    display: flex;
    flex-direction: column;
    border-radius: var(--mica-radius-xl);
    box-shadow: var(--mica-shadow-lg);
    z-index: var(--mica-z-panel);
    outline: none;
    animation: slide var(--mica-duration-slow) var(--mica-ease-out);
  }

  .sheet > :global(.panel) {
    flex: 1;
  }

  @keyframes slide {
    from {
      transform: translateX(24px);
      opacity: 0;
    }
  }

  .id {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--mica-text-2);
    white-space: nowrap;
  }

  .where {
    font-size: 12px;
    color: var(--mica-text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pill {
    font-size: 12px;
    color: var(--mica-text-2);
    padding: 5px 9px;
    border-radius: 7px;
    background: var(--mica-gray-3);
    white-space: nowrap;
  }

  .body {
    padding: var(--mica-space-4) var(--mica-space-5) var(--mica-space-6);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .parent {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--mica-text-2);
    text-align: left;
  }

  .title {
    margin: 0;
    padding: 2px 0;
    border: 0;
    background: none;
    resize: none;
    field-sizing: content;
    font-size: var(--mica-font-size-2xl);
    font-weight: 600;
    line-height: 1.2;
    letter-spacing: -0.01em;
    outline: none;
  }

  .title:focus-visible {
    box-shadow: 0 2px 0 var(--mica-accent);
  }

  .props {
    display: grid;
    grid-template-columns: 70px minmax(0, 1fr) 70px minmax(0, 1fr);
    gap: 8px 10px;
    align-items: center;
    font-size: 13px;
    padding: 10px 12px;
    border-radius: var(--mica-radius-xl);
    background: var(--mica-gray-3);
  }

  .props > label,
  .props > .label {
    color: var(--mica-text-2);
  }

  .field {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .field.wrap {
    flex-wrap: wrap;
  }

  .field > :global(.trigger) {
    flex: 1;
  }

  input[type='date'] {
    min-width: 0;
    flex: 1;
    border: 0;
    background: none;
    padding: 2px 0;
    font-size: 13px;
    color: var(--mica-text);
    cursor: pointer;
  }

  input[type='date'].overdue {
    color: var(--overdue);
    font-weight: 500;
  }

  .add,
  .clear {
    font-size: 12px;
    color: var(--mica-accent);
  }

  .clear {
    color: var(--mica-text-2);
    font-size: 15px;
    padding: 0 4px;
  }

  .none {
    color: var(--mica-text-2);
    font-size: 12px;
  }

  .labels {
    grid-column: 1 / -1;
    display: flex;
    flex-wrap: wrap;
    gap: 6px 12px;
    padding: 6px 0 2px;
  }

  .pick {
    display: flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
  }

  .description {
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
  }

  .md {
    font-size: var(--mica-font-size-md);
    line-height: 1.55;
    width: 100%;
    overflow-wrap: anywhere;
  }

  .md :global(:first-child) {
    margin-top: 0;
  }

  .md :global(p),
  .md :global(ul),
  .md :global(ol),
  .md :global(blockquote),
  .md :global(pre) {
    margin: 0 0 8px;
  }

  .md :global(h3),
  .md :global(h4),
  .md :global(h5) {
    margin: 10px 0 2px;
    font-size: var(--mica-font-size-md);
    font-weight: 600;
  }

  .md :global(ul),
  .md :global(ol) {
    padding-left: 20px;
  }

  .md :global(li.task) {
    list-style: none;
    margin-left: -20px;
  }

  .md :global(code) {
    font: 12px var(--mica-font-mono);
    background: var(--mica-gray-3);
    padding: 1px 5px;
    border-radius: var(--mica-radius-sm);
  }

  .md :global(pre) {
    background: var(--mica-gray-3);
    padding: 8px 10px;
    border-radius: var(--mica-radius-md);
    overflow-x: auto;
  }

  .md :global(pre code) {
    background: none;
    padding: 0;
  }

  .md :global(blockquote) {
    border-left: 3px solid var(--mica-gray-5);
    padding-left: 10px;
    color: var(--mica-text-2);
  }

  .md-edit {
    width: 100%;
    min-height: 140px;
    field-sizing: content;
    padding: 10px 12px;
    border-radius: var(--mica-radius-xl);
    border: 1px solid var(--mica-line);
    background: var(--mica-raised);
    font: 13px/1.5 var(--mica-font-mono);
    resize: vertical;
  }

  .hint {
    font-size: 12px;
    color: var(--mica-text-2);
  }

  .link {
    font-size: 12.5px;
    color: var(--mica-text-2);
  }

  .link:hover {
    color: var(--mica-accent);
  }

  .subhead {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    font-size: 13px;
    margin-bottom: 6px;
  }

  .bar {
    margin-left: auto;
    display: block;
    width: 80px;
    height: 6px;
    border-radius: 3px;
    background: var(--mica-gray-5);
    overflow: hidden;
  }

  .bar span {
    display: block;
    height: 100%;
    background: var(--mica-accent);
  }

  .of {
    font-size: 12px;
    font-weight: 400;
    color: var(--mica-text-2);
  }

  .box {
    border-radius: var(--mica-radius-xl);
    overflow: hidden;
    background: var(--mica-gray-3);
  }

  .kid {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 34px;
    padding: 0 12px;
    border-bottom: 1px solid var(--mica-line);
    font-size: 13px;
  }

  .kid.new {
    border-bottom: 0;
  }

  .tick {
    display: grid;
    place-items: center;
  }

  .kidopen {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    text-align: left;
    height: 100%;
  }

  .kidopen .id {
    width: 52px;
    flex: none;
  }

  .kt {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .closed .kt {
    color: var(--mica-text-2);
    text-decoration: line-through;
  }

  .agent {
    font-size: 11px;
    color: var(--agent);
  }

  .plus {
    width: 14px;
    text-align: center;
    color: var(--mica-text-2);
  }

  .new input {
    flex: 1;
    border: 0;
    background: none;
    font-size: 13px;
    outline: none;
  }

  .history {
    border-top: 1px solid var(--mica-line);
    padding-top: 10px;
    display: flex;
    flex-direction: column;
    gap: 9px;
    font-size: var(--mica-font-size-sm);
  }

  .event {
    display: flex;
    gap: 9px;
    align-items: center;
    padding: 0 10px;
    color: var(--mica-text-2);
  }

  .event.agent {
    align-items: flex-start;
    padding: 8px 10px;
    border-radius: 10px;
    color: var(--mica-text);
    background: color-mix(in srgb, var(--agent) 9%, transparent);
  }

  .avatar {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--agent);
    color: var(--mica-on-accent);
    display: grid;
    place-items: center;
    flex: none;
  }

  .what {
    flex: 1;
  }

  .sub {
    color: var(--mica-text-2);
  }

  .undo {
    color: var(--mica-accent);
  }

  .dot {
    width: 6px;
    height: 6px;
    margin: 0 7px;
    border-radius: 50%;
    background: var(--mica-gray-5);
    flex: none;
  }

  .delete {
    align-self: flex-start;
    font-size: 12.5px;
    color: var(--mica-text-2);
  }

  .delete:hover {
    color: var(--urgent);
  }

  @media (max-width: 760px) {
    .sheet {
      inset: 0;
      width: auto;
      border-radius: 0;
      box-shadow: none;
      padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom)
        env(safe-area-inset-left);
      background: var(--mica-surface);
      animation-name: rise;
    }

    .sheet > :global(.panel) {
      border: 0;
      border-radius: 0;
    }
  }

  @keyframes rise {
    from {
      transform: translateY(24px);
      opacity: 0;
    }
  }

  @media (max-width: 600px) {
    .props {
      grid-template-columns: 70px minmax(0, 1fr);
    }
  }
</style>
