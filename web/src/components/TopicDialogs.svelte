<script lang="ts">
  // The dialogs about topics and spaces, which open over any page: a new
  // topic or space, a topic's name and spaces, a topic made a space, and
  // closing or deleting with what goes along. Edit labels opens here too.
  import { Button, ConfirmDialog, Dialog, Field, RadioGroup, Select, TextField } from 'mica';
  import { untrack } from 'svelte';
  import { editTopic } from '../lib/actions';
  import { themeOf } from '../lib/color';
  import { addedSpaces, setSpaces, topicSpaces } from '../lib/space-items';
  import { closeSpace, topicClosed } from '../lib/closing';
  import { createSpace, sortedSpaces } from '../lib/spaces';
  import type { Screen } from '../lib/screen.svelte';
  import { openTasksOf, putTopicAway } from '../lib/topic-menus';
  import { createTopic, deleteSpace, heldBy, makeSpace } from '../lib/topics';
  import type { Topic } from '../lib/types';
  import type { Ask } from '../lib/ui.svelte';
  import LabelsDialog from './LabelsDialog.svelte';
  import SpacePicker from './SpacePicker.svelte';
  import OwnColor from './OwnColor.svelte';
  import PageText from './PageText.svelte';

  let { screen, ask: opened }: { screen: Screen; ask: Ask } = $props();
  // Kept while it closes, when `ui.ask` is already empty.
  const ask = untrack(() => opened);
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);
  const uid = $props.id();

  const topic = $derived('id' in ask ? replica.topics.get(ask.id) : undefined);
  const task = $derived(ask.kind === 'task-spaces' ? replica.tasks.get(ask.id) : undefined);
  /** The spaces a task is in through its topic: shown ticked, and changed on the topic. */
  const theirs = $derived.by(() => {
    const p = task ? screen.topicOf(task) : undefined;
    return p ? topicSpaces(p, replica) : [];
  });
  const space = $derived('id' in ask ? replica.spaces.get(ask.id) : undefined);

  // What the dialog opened with; it's mounted afresh for each one.
  let name = $state(untrack(() => (ask.kind === 'edit-topic' ? (topic?.name ?? '') : '')));
  let why = $state('');
  /** A new one's description. */
  let about = $state('');
  let picked = $state<string[]>(
    untrack(() => {
      if (ask.kind === 'new-topic') return ask.space ? [ask.space] : [];
      if (ask.kind === 'task-spaces' && task) return addedSpaces(task, replica).map((a) => a.id);
      return ask.kind === 'topic-spaces' && topic ? topicSpaces(topic, replica).map((a) => a.id) : [];
    }),
  );

  const close = () => (ui.ask = null);
  const names = (ids: readonly string[]) =>
    ids.flatMap((id) => replica.spaces.get(id)?.name ?? []).join(' and ');

  function addTopic() {
    const id = createTopic(replica, name, picked, about);
    if (!id) return;
    const made = name.trim();
    close();
    ui.showTopic(id);
    ui.say(`Created ${made} in ${names(picked)}`);
  }

  let color = $state(untrack(() => (ask.kind === 'edit-topic' ? (topic?.color ?? '') : '')));
  /** What an edited topic shows in with no color of its own. */
  const noColor = $derived.by(() => {
    const main = topic && topicSpaces(topic, replica)[0];
    return main && themeOf(main.color)
      ? `None, so it takes ${main.name}’s. Pick one and the whole app is in it while this topic is open.`
      : 'None, so it’s in the theme from Settings. Pick one and the whole app is in it while this topic is open.';
  });

  function saveTopic() {
    if (topic) {
      editTopic(replica, topic, name, topic.description);
      if (color !== (topic.color ?? '')) replica.edit('topic', topic.id, { color });
    }
    close();
  }

  function saveSpaces() {
    if (!topic || !picked.length) return;
    const ids = picked;
    const undo = replica.withUndo(() => setSpaces(replica, 'topic', topic.id, ids));
    close();
    ui.say(`${topic.name} is in ${names(ids)}`, undo);
  }

  function saveTaskSpaces() {
    if (!task) return;
    const { id, title } = task;
    const undo = replica.withUndo(() => setSpaces(replica, 'task', id, picked));
    const now = names([...theirs.map((a) => a.id), ...picked]);
    close();
    ui.say(now ? `${title || 'Untitled'} is in ${now}` : `${title || 'Untitled'} is in no space`, undo);
  }

  function promote() {
    if (!topic) return;
    const was = topic;
    const { id, undo } = makeSpace(replica, topic);
    ui.showSpace(id);
    ui.say(`${was.name} is a space now`, () => {
      undo();
      ui.showTopic(was.id);
    });
  }

  function addSpace(active: boolean) {
    const made = createSpace(replica, replica.spaces.values(), name, why, active, about);
    if (!made) return;
    close();
    ui.showSpace(made.id);
  }

  const held = $derived(space ? heldBy(replica, space) : { topics: [], shared: [], sharedWork: [], work: [] });
  const direct = (work: readonly unknown[]) =>
    work.length ? [`${work.length} ${work.length === 1 ? 'task or note' : 'tasks and notes'} directly in it`] : [];
  // Closing doesn't touch what's closed already; deleting takes it too.
  const counts = (p: Topic) => ask.kind !== 'close-space' || !topicClosed(p, replica);
  const alone = $derived([...held.topics.filter(counts).map((p) => p.name), ...direct(held.work)]);
  const stays = $derived([
    ...held.shared.filter(counts).map(
      (p) =>
        `${p.name}, in ${topicSpaces(p, replica)
          .filter((a) => a.id !== space?.id && a.state !== 'archived')
          .map((a) => a.name)
          .join(' and ')}`,
    ),
    ...direct(held.sharedWork),
  ]);
  const rest = $derived(
    sortedSpaces(replica.spaces.values()).filter((a) => a.id !== space?.id && a.state !== 'archived'),
  );
  let what = $state<'move' | 'delete'>('move');
  let target = $state<string | undefined>();
  const moveTo = $derived(alone.length && what === 'move' ? (target ?? rest[0]?.id ?? null) : null);

  /** What closing the topic does, in words. */
  const closing = $derived.by(() => {
    if (ask.kind !== 'close-topic' || !topic) return '';
    const n = openTasksOf(screen, topic).length;
    const spaces = topicSpaces(topic, replica)
      .filter((a) => a.state !== 'archived')
      .map((a) => a.name);
    return [
      n === 1 ? 'Its open task leaves your lists with it.' : `Its ${n} open tasks leave your lists with it.`,
      ...(spaces.length > 1 ? [`It closes in ${spaces.slice(0, -1).join(', ')} and ${spaces.at(-1)}.`] : []),
      'Reopen it and everything is back as it was.',
    ].join(' ');
  });

  function putSpaceAway() {
    if (!space) return;
    const was = space;
    const undo = closeSpace(replica, space);
    ui.showSpaces();
    ui.say(`Closed ${was.name}`, undo);
  }

  function removeSpace() {
    if (!space) return;
    const was = space;
    const undo = deleteSpace(replica, space, moveTo);
    ui.showSpaces();
    ui.say(`Deleted ${was.name}`, undo);
  }
</script>

{#snippet description()}
  <Field label="Description" mode="text">
    <PageText of="new" text={about} onsave={(text) => (about = text)} live picker={false} placeholder="What it’s for, and links to keep at hand" />
  </Field>
{/snippet}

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
      {@render description()}
      <h3>Spaces</h3>
      <SpacePicker {screen} value={picked} onchange={(ids) => (picked = ids)} />
      <p>Pick at least one. With several, the first is the main space: the topic takes its color unless it has its own, and its time counts there.</p>
    </div>
    {#snippet footer()}
      <Button onclick={close}>Cancel</Button>
      <Button variant="primary" type="submit" disabled={!name.trim() || !picked.length}>Create topic</Button>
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
{:else if ask.kind === 'topic-spaces' && topic}
  <Dialog open title="Spaces for {topic.name}" onclose={close} onsubmit={saveSpaces}>
    <div class="fields">
      <SpacePicker {screen} value={picked} onchange={(ids) => (picked = ids)} />
      <p>Pick at least one. With several, the first is the main space: the topic takes its color unless it has its own, and its time counts there.</p>
    </div>
    {#snippet footer()}
      <Button onclick={close}>Cancel</Button>
      <Button variant="primary" type="submit" disabled={!picked.length}>Save</Button>
    {/snippet}
  </Dialog>
{:else if ask.kind === 'task-spaces' && task}
  <Dialog open title="Spaces for {task.title || 'Untitled'}" onclose={close} onsubmit={saveTaskSpaces}>
    <div class="fields">
      <SpacePicker {screen} value={picked} locked={theirs} onchange={(ids) => (picked = ids)} />
      <p>
        {theirs.length
          ? 'It stays in its topic’s spaces. Its time counts in the topic’s main space.'
          : 'With several, the first is the main space, where its time counts.'}
      </p>
    </div>
    {#snippet footer()}
      <Button onclick={close}>Cancel</Button>
      <Button variant="primary" type="submit">Save</Button>
    {/snippet}
  </Dialog>
{:else if ask.kind === 'make-space' && topic}
  <ConfirmDialog
    open
    tone="primary"
    title="Make {topic.name} a space?"
    description="Its tasks, notes and canvas move into the new space, and the topic goes away."
    confirm="Make it a space"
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
{:else if ask.kind === 'labels'}
  <LabelsDialog {screen} onclose={close} />
{:else if ask.kind === 'new-space'}
  <Dialog open title="New space" onclose={close} onsubmit={() => addSpace(true)}>
    <div class="fields">
      <TextField label="Space name" bind:value={name} placeholder="Health" autofocus />
      <TextField label="Why it matters" bind:value={why} placeholder="Feel good on a Monday" />
      {@render description()}
    </div>
    {#snippet footer()}
      <Button onclick={close}>Cancel</Button>
      <Button disabled={!name.trim()} onclick={() => addSpace(false)}>Add to Someday</Button>
      <Button variant="primary" type="submit" disabled={!name.trim()}>Create space</Button>
    {/snippet}
  </Dialog>
{:else if ask.kind === 'close-space' && space}
  <ConfirmDialog open tone="primary" title="Close {space.name}?" confirm="Close space" onconfirm={putSpaceAway} onclose={close}>
    <div class="fields">
      {@render list('Closes with it', alone)}
      {@render list('Stays open in another space', stays)}
      <p>Reopen it and everything is back as it was.</p>
    </div>
  </ConfirmDialog>
{:else if ask.kind === 'delete-space' && space}
  <ConfirmDialog open title="Delete {space.name}?" confirm="Delete space" onconfirm={removeSpace} onclose={close}>
    <div class="fields">
      {@render list('Stays in another space', stays)}
      {@render list('Has no other space', alone)}
      {#if alone.length && rest.length}
        <RadioGroup
          id="{uid}-what"
          label="What happens to it"
          options={[
            { value: 'move', label: 'Move it to another space' },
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
        <p>There’s no other space to move it to, so it’s deleted too.</p>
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
