<script lang="ts">
  // Settings, over the page he was on, which Back returns to: each space's
  // hours and day length, a way to the spaces, how tasks open, the view
  // topics and areas open in, when his evening starts (for Today's
  // move-to-tomorrow card), the day his weeks start on (for the calendar and
  // the day strips), how long after closing work is archived for him,
  // whether this device keeps a copy, the sync state, and sign out. Signing
  // out wipes the device's copy, then goes to the login service's sign-out
  // page; with none set on the server, there's no Sign out.
  import { Button, Dialog, ListRow, PageHeader, SegmentedControl, Select, Subhead, Switch, TextField, TimeField, formatDuration } from 'mica';
  import { tick, untrack } from 'svelte';
  import type { Screen } from '../lib/screen.svelte';
  import { MAX_ARCHIVE_DAYS, WEEK_DAYS, archiveDaysOf, areaViewOf, openInOf, setArchiveAfter, setAreaView, setEveningAt, setOpenIn, setTopicView, setWeekStart, settingsOf, topicViewOf, weekStartOf } from '../lib/settings';
  import type { AreaView, OpenIn, TopicView } from '../lib/types';
  import { sinceText } from '../lib/view';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const session = $derived(screen.session);
  const sync = $derived(session.sync);
  const eveningAt = $derived(settingsOf(session.replica).evening_at);
  const weekStart = $derived(weekStartOf(session.replica));
  const openIn = $derived(openInOf(session.replica));
  const OPEN_IN: { value: OpenIn; label: string }[] = [
    { value: 'page', label: 'Full page' },
    { value: 'side', label: 'Side bar' },
  ];
  const topicView = $derived(topicViewOf(session.replica));
  const areaView = $derived(areaViewOf(session.replica));
  const TOPIC_VIEWS: { value: TopicView; label: string }[] = [
    { value: 'list', label: 'List' },
    { value: 'board', label: 'Board' },
    { value: 'canvas', label: 'Canvas' },
  ];
  const AREA_VIEWS: { value: AreaView; label: string }[] = [
    { value: 'tasks', label: 'Tasks' },
    { value: 'canvas', label: 'Canvas' },
  ];
  const archiveAfter = $derived(settingsOf(session.replica).archive_after_days);
  /** The delay as typed; it saves when the field loses focus or on Enter. */
  let archiveText = $state(untrack(() => String(settingsOf(screen.session.replica).archive_after_days ?? '')));
  let archiveBad = $state(false);

  function saveArchive() {
    const days = archiveDaysOf(archiveText);
    archiveBad = days === undefined;
    if (days === undefined) return;
    setArchiveAfter(session.replica, days);
    archiveText = String(days ?? '');
  }
  const days = WEEK_DAYS.map((label, value) => ({ value, label }));
  const host = typeof location === 'undefined' ? 'slate' : location.host;

  let confirming = $state(false);
  let busy = $state(false);

  const status = $derived(
    {
      connecting: 'Connecting…',
      online: sync.syncedAt ? `Synced to ${host} ${sinceText(sync.syncedAt, screen.now.getTime())}` : `Synced to ${host}`,
      offline: "Offline. Changes made here wait until it's back.",
      'signed-out': 'Signing you in again…',
      stopped: 'Stopped in this tab. Reload to go on.',
    }[sync.connection],
  );

  // Focus comes in with the page, so the keys scroll it, and goes back to
  // what opened it, unless he has put it elsewhere, like the sidebar.
  let page: HTMLElement | undefined = $state();
  $effect(() => {
    const from = document.activeElement as HTMLElement | null;
    page?.focus({ preventScroll: true });
    return () =>
      void tick().then(() => {
        if (document.activeElement === document.body && from?.isConnected) from.focus({ preventScroll: true });
      });
  });

  let held = $state(0);
  let keep = $state(untrack(() => !screen.session.onlineOnly));

  async function keepCopy(on: boolean) {
    busy = true;
    held = 0;
    if (!(await session.setOnlineOnly(!on))) {
      // Turning the copy off now would lose changes that haven't synced.
      held = session.unsynced;
      keep = true;
      busy = false;
    }
  }

  /** One space's hours in a line, like "40h a week, 8h days". */
  function hoursLine(weekly: number | null | undefined, day: number | null | undefined): string {
    const parts = [weekly ? `${formatDuration(weekly)} a week` : '', day ? `${formatDuration(day)} days` : ''];
    return parts.filter(Boolean).join(', ') || 'No hours set';
  }

  async function signOut() {
    busy = true;
    await session.signOut();
  }
</script>

<main class="settings" aria-label="Settings" tabindex="-1" bind:this={page}>
  <PageHeader title="Settings" sticky back={() => (ui.settings = false)} />
  <div class="body">
    {#if screen.spaces.length}
      <section aria-label="Hours">
        <Subhead title="Hours">
          {#snippet actions()}
            <Button variant="ghost" size="sm" onclick={() => ui.showSpaces()}>Manage spaces</Button>
          {/snippet}
        </Subhead>
        <ul>
          {#each screen.spaces as space (space.id)}
            <ListRow>
              {space.name}
              {#snippet description()}{hoursLine(space.weekly_min, space.day_min)}{/snippet}
              {#snippet end()}<Button size="sm" onclick={() => (ui.hours = space.id)}>Set hours</Button>{/snippet}
            </ListRow>
          {/each}
        </ul>
      </section>
    {/if}
    <section aria-label="Tasks and notes">
      <Subhead title="Tasks and notes" />
      <ul>
        <ListRow>
          Open tasks and notes in
          {#snippet description()}
            {openIn === 'page'
              ? 'A full page has room for long notes, and Back returns to your place.'
              : 'The side bar keeps the list beside what you open. Phones always use a full page.'}
          {/snippet}
          {#snippet end()}
            <SegmentedControl
              size="sm"
              label="Open tasks and notes in"
              options={OPEN_IN}
              value={openIn}
              onchange={(how) => setOpenIn(session.replica, how)}
            />
          {/snippet}
        </ListRow>
      </ul>
    </section>
    <section aria-label="Areas and topics">
      <Subhead title="Areas and topics" />
      <ul>
        <ListRow>
          Open topics in
          {#snippet description()}A topic you switch keeps its view in this browser. Phones show the list.{/snippet}
          {#snippet end()}
            <SegmentedControl
              size="sm"
              label="Open topics in"
              options={TOPIC_VIEWS}
              value={topicView}
              onchange={(view) => setTopicView(session.replica, view)}
            />
          {/snippet}
        </ListRow>
        <ListRow>
          Open areas in
          {#snippet description()}An area you switch keeps its view too.{/snippet}
          {#snippet end()}
            <SegmentedControl
              size="sm"
              label="Open areas in"
              options={AREA_VIEWS}
              value={areaView}
              onchange={(view) => setAreaView(session.replica, view)}
            />
          {/snippet}
        </ListRow>
      </ul>
    </section>
    <section aria-label="Your day">
      <Subhead title="Your day" />
      <ul>
        <ListRow>
          Evening starts
          {#snippet description()}
            {eveningAt
              ? "From then, Today offers to move what's left to tomorrow."
              : "Not set, so Today won't offer to move what's left to tomorrow."}
          {/snippet}
          {#snippet end()}
            <TimeField
              size="sm"
              label="Evening starts"
              value={eveningAt ?? undefined}
              onchange={(v) => setEveningAt(session.replica, v ?? null)}
            />
            {#if eveningAt}
              <Button variant="ghost" size="sm" onclick={() => setEveningAt(session.replica, null)}>Clear</Button>
            {/if}
          {/snippet}
        </ListRow>
        <ListRow>
          Week starts on
          {#snippet description()}The calendar's week and the day strips start on this day.{/snippet}
          {#snippet end()}
            <Select
              size="sm"
              label="Week starts on"
              options={days}
              value={weekStart}
              onchange={(d) => setWeekStart(session.replica, d)}
            />
          {/snippet}
        </ListRow>
      </ul>
    </section>
    <section aria-label="Archive">
      <Subhead title="Archive" />
      <ul>
        <ListRow>
          Archive closed work after
          {#snippet description()}
            {#if archiveBad}
              <span role="alert">Use a whole number of days from 1 to {MAX_ARCHIVE_DAYS}.</span>
            {:else}
              {archiveAfter
                ? `Done and canceled tasks, notes and topics are archived ${archiveAfter === 1 ? '1 day' : `${archiveAfter} days`} after they close, in every space. Open work never is.`
                : 'Not set, so nothing is archived for you. Setting it archives closed work older than that right away.'}
            {/if}
          {/snippet}
          {#snippet end()}
            <TextField
              size="sm"
              label="Days before closed work is archived"
              hideLabel
              inputmode="numeric"
              class="days"
              bind:value={archiveText}
              invalid={archiveBad}
              onblur={saveArchive}
              onkeydown={(e: KeyboardEvent) => e.key === 'Enter' && saveArchive()}
            >
              {#snippet end()}days{/snippet}
            </TextField>
            {#if archiveAfter}
              <Button variant="ghost" size="sm" onclick={() => ((archiveText = ''), saveArchive())}>Clear</Button>
            {/if}
          {/snippet}
        </ListRow>
      </ul>
    </section>
    <section aria-label="This device">
      <Subhead title="This device" />
      <ul>
        <ListRow>
          Keep a copy on this device
          {#snippet description()}
            {#if held}
              <span role="alert">
                {held === 1 ? '1 change hasn’t' : `${held} changes haven’t`} synced yet, so the copy stays on for now. Try
                again once you're online.
              </span>
            {:else}
              Opens instantly and works offline. Off keeps nothing here and loads everything each time. Changing it reloads
              slate.
            {/if}
          {/snippet}
          {#snippet end()}
            <Switch
              aria-label="Keep a copy on this device"
              bind:checked={keep}
              disabled={busy}
              onchange={() => keepCopy(keep)}
            />
          {/snippet}
        </ListRow>
        <ListRow>
          Sync
          {#snippet description()}<span role="status">{status}</span>{/snippet}
        </ListRow>
        {#if session.signOutUrl}
          <ListRow>
            Sign out
            {#snippet description()}Wipes slate's copy on this device too.{/snippet}
            {#snippet end()}
              <Button variant="danger" size="sm" onclick={() => (confirming = true)}>Sign out</Button>
            {/snippet}
          </ListRow>
        {/if}
      </ul>
    </section>
  </div>
</main>

<Dialog bind:open={confirming} alert size="sm" title="Sign out and wipe this device?">
  <p class="warn">
    This wipes slate's copy on this device, then signs you out with your login service.
    {#if session.unsynced}
      {session.unsynced === 1 ? '1 change hasn’t' : `${session.unsynced} changes haven’t`} synced yet{sync.connection ===
      'online'
        ? ' and will be sent first.'
        : ' and will be lost.'}
    {/if}
  </p>
  {#snippet footer()}
    <Button autofocus onclick={() => (confirming = false)}>Cancel</Button>
    <Button variant="danger" loading={busy} onclick={signOut}>Sign out and wipe</Button>
  {/snippet}
</Dialog>

<style>
  /* Over the page it was opened from, as a task's page is, and clear of the
     notch, status bar and home bar on iPad and iPhone. */
  .settings {
    position: absolute;
    inset: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) 0;
    overflow-y: auto;
    outline: none;
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-6);
    max-width: 760px;
    padding: var(--mica-space-4) 0 var(--mica-space-8);
  }

  .body :global(.mica-subhead) {
    padding: 0 var(--mica-space-4);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  /* A setting says what it does in full, and where that leaves its control
     no room, like on a phone, the control goes under the words. */
  .body :global(.mica-list-row) {
    flex-wrap: wrap;
    row-gap: 0;
    padding-block: var(--mica-space-2);
  }

  .body :global(.mica-list-row-main) {
    flex-basis: 13rem;
  }

  .body :global(.mica-list-row-description) {
    white-space: normal;
  }

  .body :global(.mica-list-row-end) {
    margin-left: 0;
    padding-block: var(--mica-space-2);
  }

  .body :global(.days) {
    width: 7rem;
  }

  .warn {
    color: var(--mica-on-surface-variant);
  }
</style>
