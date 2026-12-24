<script lang="ts">
  // What a task is tracked with: what's in its way, what it's in the way of,
  // and what it's related to. A row ticks, opens or lets go of the other one.
  // The box below finds a task or note, or makes a task, and connects it.
  import { Button, Checkbox, Combobox, Icon, ListGroup, ListRow, Select } from 'mica';
  import { tick } from 'svelte';
  import { setStatus } from '../lib/actions';
  import { reopenHome } from '../lib/closing';
  import { addLink, removeLinks, ROLE_NAMES, ROLES, type Role, type TaskLink } from '../lib/links';
  import { quoted, titleOf } from '../lib/names';
  import { needsPlan, planSpan } from '../lib/plan';
  import { askPlan, changeStatus, planning } from '../lib/planning.svelte';
  import { labelColor, parseQuickAdd } from '../lib/quickadd';
  import { relatedText } from '../lib/relations';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote, type Task } from '../lib/types';
  import { isClosed, planLabel, visible } from '../lib/view';
  import CardIcon from './CardIcon.svelte';

  let { screen, task }: { screen: Screen; task: Task } = $props();
  const replica = $derived(screen.session.replica);
  const links = $derived(screen.linksOf(task));

  /** Open work by its day, then notes, then what's finished. */
  const order = (t: Task) => (isClosed(t) ? '2' : isNote(t) ? '1' : `0${t.do_on ?? '9999'}`);
  const byDay = (a: TaskLink, b: TaskLink) => (order(a.other) < order(b.other) ? -1 : order(a.other) > order(b.other) ? 1 : 0);
  const groups = $derived(
    (['blocked_by', 'blocks', 'relates'] as const)
      .map((how) => ({ how, rows: links.filter((l) => l.role === how).sort(byDay) }))
      .filter((g) => g.rows.length),
  );

  let role = $state<Role>('relates');
  let pick = $state<string | undefined>();
  let finding = $state(false);
  let input = $state<HTMLInputElement | null>(null);
  /** Counts what was added: the box is made again after each, or it would take the same place in its list twice for no change. */
  let added = $state(0);
  const roles = ROLES.map((value) => ({ value, label: ROLE_NAMES[value] }));
  /** One that's connected another way can be picked too, which changes how. A note is never in the way. */
  const others = $derived.by(() => {
    const now = new Map(links.map((l) => [l.other.id, l.role]));
    return [...replica.tasks.values()]
      .filter((t) => !t.deleted && t.id !== task.id && now.get(t.id) !== role && (role === 'relates' || !isNote(t)))
      .map((t) => ({
        value: t.id,
        label: titleOf(t),
        hint: now.has(t.id) ? ROLE_NAMES[now.get(t.id)!] : screen.homeOf(t)?.name,
        keywords: `${t.short_id ?? ''} ${t.old_id ?? ''}`,
      }));
  });

  /** Ready for the next one, so several go in a row. */
  async function again() {
    pick = undefined;
    await tick();
    added++;
    await tick();
    // The plan's box has the focus while it asks.
    if (!planning.asked) input?.focus();
    finding = false;
  }

  function connect(id: string) {
    replica.makeHeld(task.id);
    addLink(replica, task.id, id, role);
    void again();
  }

  /**
   * A new task in this one's topic or space, read like a new card's title:
   * "Buy screws 15m fri". One with no estimate or no day asks for them, and
   * stays a note if he doesn't say.
   */
  function create(text: string) {
    replica.makeHeld(task.id);
    const p = parseQuickAdd(text, {
      labels: [...replica.labels.values()].filter((l) => !l.deleted),
      topics: visible(replica.topics.values()),
      spaces: screen.spaces,
      today: screen.now,
    });
    const planned = p.estimate !== null && p.doOn !== null;
    let id = '';
    const undo = replica.withUndo(() => {
      id = replica.create('task', {
        // A repeat makes a habit elsewhere; here it's only words.
        title: p.repeat || !p.title ? text.trim() : p.title,
        topic_id: p.topic?.id ?? (p.space ? null : task.topic_id),
        space_id: p.space?.id ?? (p.topic ? null : task.space_id),
        status: planned ? 'todo' : null,
        estimate: p.estimate,
        do_on: p.doOn,
        do_until: p.doUntil,
        do_at: p.doAt,
        due: p.due,
        priority: p.priority ?? 0,
        labels: [...p.labels.map((l) => l.id), ...p.newLabels.map((name) => replica.create('label', { name, color: labelColor(name) }))],
      });
      addLink(replica, task.id, id, role);
      if (planned) reopenHome(replica, replica.tasks.get(id)!);
    });
    const made = replica.tasks.get(id)!;
    screen.ui.say(planned ? `Added ${quoted(made)}` : `Saved as a note: ${quoted(made)}`, undo);
    if (!planned) changeStatus(screen, made, 'todo');
    void again();
  }

  function open(t: Task) {
    screen.ui.selected = t.id;
    screen.ui.open = t.id;
  }

  function remove(l: TaskLink) {
    const text = { relates: 'isn’t related any more', blocked_by: 'isn’t in the way any more', blocks: 'isn’t blocked by this any more' };
    screen.ui.say(`${quoted(l.other)} ${text[l.role]}`, removeLinks(replica, l.links));
  }
</script>

<div class="relations">
  {#each groups as { how, rows } (how)}
    <ListGroup title={how === 'relates' ? relatedText(rows) : ROLE_NAMES[how]} collapsible={how === 'relates'}>
      {#each rows as l (l.other.id)}
        {@const t = l.other}
        {@const day = isNote(t) || isClosed(t) ? null : planLabel(t, planSpan(t), screen.now)}
        <ListRow class="mica-reveal-scope" muted={isClosed(t)} onclick={() => open(t)}>
          {#snippet leading()}
            {#if isNote(t)}
              <CardIcon task={t} />
            {:else}
              <Checkbox
                shape="round"
                aria-label="Done: {titleOf(t)}"
                checked={t.status === 'done'}
                onchange={() => (t.status === 'done' ? setStatus(replica, t, 'todo') : void changeStatus(screen, t, 'done'))}
              />
            {/if}
          {/snippet}
          {titleOf(t)}
          {#snippet end()}
            {#if needsPlan(t)}
              <Button variant="ghost" size="sm" onclick={() => askPlan(t)}>Plan it</Button>
            {:else if day}{day.text}{/if}
            <Button variant="ghost" size="sm" class="mica-reveal" label="Remove {titleOf(t)} from here" onclick={() => remove(l)}>
              {#snippet icon()}<Icon name="close" />{/snippet}
            </Button>
          {/snippet}
        </ListRow>
      {/each}
    </ListGroup>
  {/each}
  <div class="add">
    <Select size="sm" label="How it’s connected" options={roles} value={role} onchange={(v) => (role = v)} />
    {#key added}
      <Combobox
        size="sm"
        label="{ROLE_NAMES[role]} a task"
        placeholder={role === 'relates' ? 'Find a task or note, or type a new task' : 'Find a task, or type a new one'}
        class="pick"
        options={others}
        labels={{ create: (text) => `New task “${text}”` }}
        bind:value={pick}
        bind:open={finding}
        bind:ref={input}
        oninput={() => (finding = true)}
        onchange={connect}
        oncreate={create}
      >
        {#snippet icon(option)}
          {@const t = replica.tasks.get(option.value)}
          {#if t}<CardIcon task={t} />{/if}
        {/snippet}
      </Combobox>
    {/key}
  </div>
</div>

<style>
  .relations {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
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
</style>
