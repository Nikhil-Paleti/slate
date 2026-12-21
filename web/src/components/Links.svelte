<script lang="ts">
  // A task's links in its panel: what it blocks, is blocked by, relates to,
  // led to or came from. Each row opens the other task; the box below
  // links another one.
  import { Button, Combobox, Icon, ListGroup, ListRow, Select, StatusIcon } from 'mica';
  import { addLink, linksOf, removeLink, restoreLink, ROLE_NAMES, ROLES, type Role, type TaskLink } from '../lib/links';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote, type Task } from '../lib/types';

  let { screen, task }: { screen: Screen; task: Task } = $props();
  const replica = $derived(screen.session.replica);
  const links = $derived(linksOf(replica.links.values(), replica.tasks, task.id));

  let role = $state<Role>('relates');
  let pick = $state<string | undefined>();
  const roleOptions = ROLES.map((r) => ({ value: r, label: ROLE_NAMES[r] }));
  const linked = $derived(new Set(links.map((l) => l.other.id)));
  const others = $derived(
    [...replica.tasks.values()]
      .filter((t) => !t.deleted && t.id !== task.id && !linked.has(t.id))
      .map((t) => ({ value: t.id, label: t.title || 'Untitled', hint: screen.key(t), keywords: screen.key(t) })),
  );

  function link(otherId: string) {
    addLink(replica, task.id, otherId, role);
    pick = undefined;
  }

  function open(l: TaskLink) {
    screen.ui.selected = l.other.id;
    screen.ui.open = l.other.id;
  }

  function remove(l: TaskLink) {
    removeLink(replica, l.link);
    screen.ui.say(`Removed the link to ${screen.key(l.other)}`, () => restoreLink(replica, l.link));
  }
</script>

<div class="links">
  {#if links.length}
    <ListGroup title="Links" collapsible={false}>
      {#each links as l (l.link.id)}
        <ListRow onclick={() => open(l)}>
          {#snippet leading()}
            {#if isNote(l.other)}<Icon name="note" size="sm" />{:else}<StatusIcon status={l.other.status} />{/if}
          {/snippet}
          <span class="role">{ROLE_NAMES[l.role]}</span>
          <span class="key">{screen.key(l.other)}</span>
          {l.other.title || 'Untitled'}
          {#snippet end()}
            <Button variant="ghost" size="sm" label="Remove the link to {screen.key(l.other)}" onclick={() => remove(l)}>
              {#snippet icon()}<Icon name="close" size="sm" />{/snippet}
            </Button>
          {/snippet}
        </ListRow>
      {/each}
    </ListGroup>
  {/if}
  <div class="add">
    <Select size="sm" label="How it's linked" options={roleOptions} value={role} onchange={(v) => (role = v)} />
    <Combobox
      size="sm"
      label="Link a task"
      placeholder="Link a task or note"
      class="pick"
      options={others}
      bind:value={pick}
      onchange={link}
    >
      {#snippet icon(option)}
        {@const t = replica.tasks.get(option.value)}
        {#if t && isNote(t)}<Icon name="note" size="sm" />{:else if t}<StatusIcon status={t.status} />{/if}
      {/snippet}
    </Combobox>
  </div>
</div>

<style>
  .links {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  .add {
    display: flex;
    gap: var(--mica-space-2);
    align-items: center;
  }

  .add :global(.pick) {
    flex: 1;
    min-width: 0;
  }

  .role {
    color: var(--mica-on-surface-variant);
    margin-inline-end: var(--mica-space-1);
  }

  .key {
    font-family: var(--mica-font-mono);
    font-size: var(--mica-font-size-xs);
    color: var(--mica-on-surface-variant);
    margin-inline-end: var(--mica-space-2);
  }
</style>
