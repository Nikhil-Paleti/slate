<script lang="ts">
  // Settings: each space's hours and day length, a way to the spaces,
  // when his evening starts (for Today's move-to-tomorrow card), the day
  // his weeks start on (for the calendar and the day strips),
  // how long after closing work is archived for him, how tasks open, the view
  // topics and areas open in,
  // whether this device keeps a copy, the sync state, and sign out. Signing out wipes the device's copy, then goes to the login
  // service's sign-out page; with none set on the server, there's no Sign out.
  import { Button, Dialog, SegmentedControl, Select, Switch, TextField, TimeField, formatDuration } from 'mica';
  import { untrack } from 'svelte';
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

  let open = $state(true);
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

  function close() {
    ui.settings = false;
  }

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

  /** Swaps this dialog for one that can't sit on top of it. */
  function swap(go: () => void) {
    ui.settings = false;
    go();
  }

  async function signOut() {
    busy = true;
    await session.signOut();
  }
</script>

<Dialog bind:open title="Settings" size="md" onclose={close}>
  <div class="rows">
    {#if screen.spaces.length}
      <section class="hours" aria-label="Hours">
        <strong>Hours</strong>
        {#each screen.spaces as space (space.id)}
          <div class="space">
            <div class="text">
              <span>{space.name}</span>
              <small class="note">{hoursLine(space.weekly_min, space.day_min)}</small>
            </div>
            <Button size="sm" onclick={() => swap(() => (ui.hours = space.id))}>Set hours</Button>
          </div>
        {/each}
        <div class="link">
          <Button variant="ghost" size="sm" onclick={() => swap(() => ui.showSpaces())}>Manage spaces</Button>
        </div>
      </section>
    {/if}
    <section class="day" aria-label="Tasks and notes">
      <strong>Tasks and notes</strong>
      <div class="space">
        <div class="text">
          <span>Open tasks and notes in</span>
          <small class="note">
            {openIn === 'page'
              ? 'A full page has room for long notes, and Back returns to your place.'
              : 'The side bar keeps the list beside what you open. Phones always use a full page.'}
          </small>
        </div>
        <div class="pick">
          <SegmentedControl
            size="sm"
            label="Open tasks and notes in"
            options={OPEN_IN}
            value={openIn}
            onchange={(how) => setOpenIn(session.replica, how)}
          />
        </div>
      </div>
    </section>
    <section class="day" aria-label="Areas and topics">
      <strong>Areas and topics</strong>
      <div class="space">
        <div class="text">
          <span>Open topics in</span>
          <small class="note">Switch the view on one topic and it keeps that, in this browser. Phones always show the list.</small>
        </div>
        <div class="pick">
          <SegmentedControl
            size="sm"
            label="Open topics in"
            options={TOPIC_VIEWS}
            value={topicView}
            onchange={(view) => setTopicView(session.replica, view)}
          />
        </div>
      </div>
      <div class="space">
        <div class="text">
          <span>Open areas in</span>
          <small class="note">Each area keeps the view you switch it to, the same way.</small>
        </div>
        <div class="pick">
          <SegmentedControl
            size="sm"
            label="Open areas in"
            options={AREA_VIEWS}
            value={areaView}
            onchange={(view) => setAreaView(session.replica, view)}
          />
        </div>
      </div>
    </section>
    <section class="day" aria-label="Your day">
      <strong>Your day</strong>
      <div class="space">
        <div class="text">
          <span>Evening starts</span>
          <small class="note">
            {eveningAt
              ? "From then, Today offers to move what's left to tomorrow."
              : "Not set, so Today won't offer to move what's left to tomorrow."}
          </small>
        </div>
        <div class="evening">
          <TimeField
            size="sm"
            label="Evening starts"
            value={eveningAt ?? undefined}
            onchange={(v) => setEveningAt(session.replica, v ?? null)}
          />
          {#if eveningAt}
            <Button variant="ghost" size="sm" onclick={() => setEveningAt(session.replica, null)}>Clear</Button>
          {/if}
        </div>
      </div>
      <div class="space">
        <div class="text">
          <span>Week starts on</span>
          <small class="note">The calendar's week and the day strips start on this day.</small>
        </div>
        <div class="pick">
          <Select
            size="sm"
            label="Week starts on"
            options={days}
            value={weekStart}
            onchange={(d) => setWeekStart(session.replica, d)}
          />
        </div>
      </div>
    </section>
    <section class="day" aria-label="Archive">
      <strong>Archive</strong>
      <div class="space">
        <div class="text">
          <span>Archive closed work after</span>
          <small class="note">
            {archiveAfter
              ? `Done and canceled tasks, notes and topics are archived ${archiveAfter === 1 ? '1 day' : `${archiveAfter} days`} after they close, in every space. Open work never is.`
              : 'Not set, so nothing is archived for you. Setting it archives closed work older than that right away.'}
          </small>
        </div>
        <div class="evening">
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
        </div>
      </div>
      {#if archiveBad}
        <small class="note" role="alert">Use a whole number of days from 1 to {MAX_ARCHIVE_DAYS}.</small>
      {/if}
    </section>
    <Switch
      bind:checked={keep}
      disabled={busy}
      description="Opens instantly and works offline. Off keeps nothing here and loads everything each time. Changing it reloads slate."
      onchange={() => keepCopy(keep)}
    >
      Keep a copy on this device
    </Switch>
    {#if held}
      <p class="note" role="alert">
        {held === 1 ? '1 change hasn’t' : `${held} changes haven’t`} synced yet, so the copy stays on for now. Try again
        once you're online.
      </p>
    {/if}
    <div class="text">
      <strong>Sync</strong>
      <small class="note" role="status">{status}</small>
    </div>
    {#if session.signOutUrl}
      <div>
        <Button variant="danger" onclick={() => (confirming = true)}>Sign out</Button>
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <Button variant="primary" onclick={() => (open = false)}>Done</Button>
  {/snippet}
</Dialog>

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
  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
  }

  .rows :global(.mica-switch) {
    width: 100%;
  }

  .hours,
  .day {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  /* The day's name in full: the note beside it wraps instead. */
  .pick {
    flex: none;
  }

  .evening :global(.days) {
    width: 7rem;
  }

  /* The button's words, not its clear edge, line up with the text above. */
  .link {
    margin-left: calc(-1 * var(--mica-space-3));
  }

  .evening {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .space {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--mica-space-3);
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .note,
  .warn {
    color: var(--mica-on-surface-variant);
  }
</style>
