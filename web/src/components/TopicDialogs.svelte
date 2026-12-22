<script lang="ts">
  // The dialogs about topics and areas, which open over any page: a new
  // topic or area, a topic's name and areas, a topic made an area, and
  // closing or deleting with what goes along.
  import { Button, ConfirmDialog, Dialog, RadioGroup, Select, TextField } from 'mica';
  import { untrack } from 'svelte';
  import { editProject } from '../lib/actions';
  import { themeOf } from '../lib/color';
  import { addedAreas, setAreas, topicAreas } from '../lib/areas';
  import { closeArea, topicClosed } from '../lib/closing';
  import { createInterest, sortedInterests } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import { openTasksOf, putTopicAway } from '../lib/topic-menus';
  import { createTopic, deleteArea, heldBy, makeArea } from '../lib/topics';
  import { isNote, type Project } from '../lib/types';
  import type { Ask } from '../lib/ui.svelte';
  import AreaPicker from './AreaPicker.svelte';
  import OwnColor from './OwnColor.svelte';

  let { screen, ask: opened }: { screen: Screen; ask: Ask } = $props();
  // Kept while it closes, when `ui.ask` is already empty.
  const ask = untrack(() => opened);
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);
  const uid = $props.id();

  const topic = $derived('id' in ask ? replica.projects.get(ask.id) : undefined);
  const task = $derived(ask.kind === 'task-areas' ? replica.tasks.get(ask.id) : undefined);
  /** The areas a task is in through its topic: shown ticked, and changed on the topic. */
  const theirs = $derived.by(() => {
    const p = task ? screen.projectOf(task) : undefined;
    return p ? topicAreas(p, replica) : [];
  });
  const area = $derived('id' in ask ? replica.interests.get(ask.id) : undefined);

  // What the dialog opened with; it's mounted afresh for each one.
  let name = $state(untrack(() => (ask.kind === 'edit-topic' ? (topic?.name ?? '') : '')));
  let why = $state('');
  let picked = $state<string[]>(
    untrack(() => {
      if (ask.kind === 'new-topic') return ask.area ? [ask.area] : [];
      if (ask.kind === 'task-areas' && task) return addedAreas(task, replica).map((a) => a.id);
      return ask.kind === 'topic-areas' && topic ? topicAreas(topic, replica).map((a) => a.id) : [];
    }),
  );
  /** The space a new topic goes in when every space shows. */
  let spaceId = $state(untrack(() => (screen.space !== 'all' ? screen.space : null) ?? screen.spaces[0]?.id));

  const close = () => (ui.ask = null);
  const names = (ids: readonly string[]) =>
    ids.flatMap((id) => replica.interests.get(id)?.name ?? []).join(' and ');

  function addTopic() {
    if (!spaceId) return;
    const id = createTopic(replica, spaceId, name, picked);
    if (!id) return;
    const made = name.trim();
    close();
    ui.showProject(id);
    ui.say(`Created ${made} in ${names(picked)}`);
  }

  let color = $state(untrack(() => (ask.kind === 'edit-topic' ? (topic?.color ?? '') : '')));
  /** What an edited topic shows in with no color of its own. */
  const noColor = $derived.by(() => {
    const main = topic && topicAreas(topic, replica)[0];
    return main && themeOf(main.color)
      ? `None, so it takes ${main.name}’s. Pick one and the whole app is in it while this topic is open.`
      : 'None, so it’s in the theme from Settings. Pick one and the whole app is in it while this topic is open.';
  });

  function saveTopic() {
    if (topic) {
      editProject(replica, topic, name, topic.description);
      if (color !== (topic.color ?? '')) replica.edit('project', topic.id, { color });
    }
    close();
  }

  function saveAreas() {
    if (!topic || !picked.length) return;
    const ids = picked;
    const undo = replica.withUndo(() => setAreas(replica, 'project', topic.id, ids));
    close();
    ui.say(`${topic.name} is in ${names(ids)}`, undo);
  }

  function saveTaskAreas() {
    if (!task) return;
    const { id, title } = task;
    const undo = replica.withUndo(() => setAreas(replica, 'task', id, picked));
    const now = names([...theirs.map((a) => a.id), ...picked]);
    close();
    ui.say(now ? `${title || 'Untitled'} is in ${now}` : `${title || 'Untitled'} is in no area`, undo);
  }

  function promote() {
    if (!topic) return;
    const was = topic;
    const { id, undo } = makeArea(replica, topic);
    ui.showInterest(id);
    ui.say(`${was.name} is an area now`, () => {
      undo();
      ui.showProject(was.id);
    });
  }

  function addArea(active: boolean) {
    const made = createInterest(replica, replica.interests.values(), name, why, active);
    if (!made) return;
    close();
    ui.showInterest(made.id);
  }

  const held = $derived(area ? heldBy(replica, area) : { topics: [], shared: [], sharedWork: [], work: [] });
  const direct = (work: readonly unknown[]) =>
    work.length ? [`${work.length} ${work.length === 1 ? 'task or note' : 'tasks and notes'} directly in it`] : [];
  // Closing doesn't touch what's closed already; deleting takes it too.
  const counts = (p: Project) => ask.kind !== 'close-area' || !topicClosed(p, replica);
  const alone = $derived([...held.topics.filter(counts).map((p) => p.name), ...direct(held.work)]);
  const stays = $derived([
    ...held.shared.filter(counts).map(
      (p) =>
        `${p.name}, in ${topicAreas(p, replica)
          .filter((a) => a.id !== area?.id && a.state !== 'archived')
          .map((a) => a.name)
          .join(' and ')}`,
    ),
    ...direct(held.sharedWork),
  ]);
  const rest = $derived(
    sortedInterests(replica.interests.values()).filter((a) => a.id !== area?.id && a.state !== 'archived'),
  );
  let what = $state<'move' | 'delete'>('move');
  let target = $state<string | undefined>();
  const moveTo = $derived(alone.length && what === 'move' ? (target ?? rest[0]?.id ?? null) : null);

  /** What closing the topic does, in words. */
  const closing = $derived.by(() => {
    if (ask.kind !== 'close-topic' || !topic) return '';
    const n = openTasksOf(screen, topic).length;
    const areas = topicAreas(topic, replica)
      .filter((a) => a.state !== 'archived')
      .map((a) => a.name);
    return [
      n === 1 ? 'Its open task leaves your lists with it.' : `Its ${n} open tasks leave your lists with it.`,
      ...(areas.length > 1 ? [`It closes in ${areas.slice(0, -1).join(', ')} and ${areas.at(-1)}.`] : []),
      'Reopen it and everything is back as it was.',
    ].join(' ');
  });

  function putAreaAway() {
    if (!area) return;
    const was = area;
    const undo = closeArea(replica, area);
    ui.showInterests();
    ui.say(`Closed ${was.name}`, undo);
  }

  function removeArea() {
    if (!area) return;
    const was = area;
    const undo = deleteArea(replica, area, moveTo);
    ui.showInterests();
    ui.say(`Deleted ${was.name}`, undo);
  }
</script>

{#snippet list(title: string, items: string[])}
  {#if items.length}
    <div class="list">
      <h3>{title}</h3>
      <ul>
        {#each items as item (item)}<li>{item}</li>{/each}
      </ul>
    </div>
  {/if}
{/snippet}

{#if ask.kind === 'new-topic'}
  <Dialog open title="New topic" onclose={close} onsubmit={addTopic}>
    <div class="fields">
      <TextField label="Topic name" bind:value={name} placeholder="Paint the hallway" autofocus />
      {#if screen.space === 'all' && screen.spaces.length > 1}
        <Select label="Space" showLabel options={screen.spaces.map((s) => ({ value: s.id, label: s.name }))} bind:value={spaceId} />
      {/if}
      <h3>Areas</h3>
      <AreaPicker {screen} value={picked} onchange={(ids) => (picked = ids)} />
      <p>Pick at least one. With several, the first is the main area: the topic takes its color unless it has its own, and its time counts there.</p>
    </div>
    {#snippet footer()}
      <Button onclick={close}>Cancel</Button>
      <Button variant="primary" type="submit" disabled={!name.trim() || !picked.length || !spaceId}>Create topic</Button>
    {/snippet}
  </Dialog>
{:else if ask.kind === 'edit-topic' && topic}
  <Dialog open title="Edit {topic.name}" onclose={close} onsubmit={saveTopic}>
    <div class="fields">
      <TextField label="Topic name" bind:value={name} autofocus />
      <OwnColor value={color} none={noColor} onchange={(picked) => (color = picked)} />
    </div>
    {#snippet footer()}
      <Button onclick={close}>Cancel</Button>
      <Button variant="primary" type="submit" disabled={!name.trim()}>Save</Button>
    {/snippet}
  </Dialog>
{:else if ask.kind === 'topic-areas' && topic}
  <Dialog open title="Areas for {topic.name}" onclose={close} onsubmit={saveAreas}>
    <div class="fields">
      <AreaPicker {screen} value={picked} onchange={(ids) => (picked = ids)} />
      <p>Pick at least one. With several, the first is the main area: the topic takes its color unless it has its own, and its time counts there.</p>
    </div>
    {#snippet footer()}
      <Button onclick={close}>Cancel</Button>
      <Button variant="primary" type="submit" disabled={!picked.length}>Save</Button>
    {/snippet}
  </Dialog>
{:else if ask.kind === 'task-areas' && task}
  <Dialog open title="Areas for {task.title || 'Untitled'}" onclose={close} onsubmit={saveTaskAreas}>
    <div class="fields">
      <AreaPicker {screen} value={picked} locked={theirs} onchange={(ids) => (picked = ids)} />
      <p>
        {theirs.length
          ? 'It stays in its topic’s areas. Its time counts in the topic’s main area.'
          : 'With several, the first is the main area, where its time counts.'}
      </p>
    </div>
    {#snippet footer()}
      <Button onclick={close}>Cancel</Button>
      <Button variant="primary" type="submit" disabled={isNote(task!) && !screen.projectOf(task!) && !picked.length}>Save</Button>
    {/snippet}
  </Dialog>
{:else if ask.kind === 'make-area' && topic}
  <ConfirmDialog
    open
    tone="primary"
    title="Make {topic.name} an area?"
    description="Its tasks, notes and canvas move into the new area, and the topic goes away."
    confirm="Make it an area"
    onconfirm={promote}
    onclose={close}
  />
{:else if ask.kind === 'close-topic' && topic}
  <ConfirmDialog
    open
    tone="primary"
    title="Close {topic.name}?"
    description={closing}
    confirm="Close topic"
    onconfirm={() => topic && putTopicAway(screen, topic)}
    onclose={close}
  />
{:else if ask.kind === 'new-area'}
  <Dialog open title="New area" size="sm" onclose={close} onsubmit={() => addArea(true)}>
    <div class="fields">
      <TextField label="Area name" bind:value={name} placeholder="Health" autofocus />
      <TextField label="Why it matters" bind:value={why} placeholder="Feel good on a Monday" />
    </div>
    {#snippet footer()}
      <Button onclick={close}>Cancel</Button>
      <Button disabled={!name.trim()} onclick={() => addArea(false)}>Add to Someday</Button>
      <Button variant="primary" type="submit" disabled={!name.trim()}>Create area</Button>
    {/snippet}
  </Dialog>
{:else if ask.kind === 'close-area' && area}
  <ConfirmDialog open tone="primary" title="Close {area.name}?" confirm="Close area" onconfirm={putAreaAway} onclose={close}>
    <div class="fields">
      {@render list('Closes with it', alone)}
      {@render list('Stays open in another area', stays)}
      <p>Reopen it and everything is back as it was.</p>
    </div>
  </ConfirmDialog>
{:else if ask.kind === 'delete-area' && area}
  <ConfirmDialog open title="Delete {area.name}?" confirm="Delete area" onconfirm={removeArea} onclose={close}>
    <div class="fields">
      {@render list('Stays in another area', stays)}
      {@render list('Has no other area', alone)}
      {#if alone.length && rest.length}
        <RadioGroup
          id="{uid}-what"
          label="What happens to it"
          options={[
            { value: 'move', label: 'Move it to another area' },
            { value: 'delete', label: 'Delete it too' },
          ]}
          bind:value={what}
        />
        {#if what === 'move'}
          <Select
            label="Move to"
            showLabel
            options={rest.map((a) => ({ value: a.id, label: a.name }))}
            value={moveTo ?? undefined}
            onchange={(v) => (target = v)}
          />
        {/if}
      {:else if alone.length}
        <p>There’s no other area to move it to, so it’s deleted too.</p>
      {/if}
    </div>
  </ConfirmDialog>
{/if}

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
  }

  h3 {
    margin: 0;
    font: var(--mica-type-title-small);
    letter-spacing: var(--mica-tracking-title-small);
  }

  p,
  li {
    margin: 0;
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-on-surface-variant);
  }

  .list ul {
    margin: var(--mica-space-1) 0 0;
    padding-left: var(--mica-space-5);
  }
</style>
