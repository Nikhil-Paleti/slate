<script lang="ts">
  // Settings, over the page he was on, which Back returns to: the spaces
  // with their hours and day length, how tasks open and whether their subtasks show, the view
  // topics and areas open in, when his evening starts (for Today's
  // move-to-tomorrow card), the day his weeks start on (for the calendar and
  // the day strips), the app's color, how long after closing work is archived for him,
  // whether this device keeps a copy, the sync state, and sign out. Signing
  // out wipes the device's copy, then goes to the login service's sign-out
  // page; with none set on the server, there's no Sign out. On a computer the
  // section names are on the left and one section shows beside them; where
  // there's no room for both, like on a phone, it's one long page.
  import { AccentPicker, Button, Dialog, Icon, ListRow, NavItem, NavSection, PageHeader, SegmentedControl, Select, Subhead, Switch, TextField, TimeField, breakpoints, type IconName } from 'mica';
  import { tick, untrack, type Snippet } from 'svelte';
  import '../lib/glyphs';
  import type { Screen } from '../lib/screen.svelte';
  import { MAX_ARCHIVE_DAYS, WEEK_DAYS, archiveDaysOf, areaViewOf, expandSubtasksOf, openInOf, setArchiveAfter, setAreaView, setEveningAt, setExpandSubtasks, setOpenIn, setThemeColor, setTopicView, setWeekStart, settingsOf, themeColorOf, topicViewOf, weekStartOf } from '../lib/settings';
  import type { AreaView, OpenIn, TopicView } from '../lib/types';
  import type { SettingsSection } from '../lib/ui.svelte';
  import { sinceText } from '../lib/view';
  import SpacesSettings from './SpacesSettings.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const session = $derived(screen.session);
  const sync = $derived(session.sync);
  /** Each section's name and icon, in order. */
  const TITLES: Record<SettingsSection, { title: string; icon: IconName }> = {
    spaces: { title: 'Spaces and hours', icon: 'layers' },
    tasks: { title: 'Tasks and notes', icon: 'checklist' },
    areas: { title: 'Areas and topics', icon: 'compass' },
    day: { title: 'Your day', icon: 'today' },
    theme: { title: 'Theme', icon: 'sun' },
    archive: { title: 'Archive', icon: 'archive' },
    device: { title: 'This device', icon: 'cloud' },
  };
  const sections = Object.keys(TITLES) as SettingsSection[];
  let width = $state(0);
  /** Room for the section names beside a section; the width is 0 until it's measured. */
  const beside = $derived(!phone && (width === 0 || width >= breakpoints.sm));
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
    { value: 'tasks', label: 'List' },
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

  // A section starts at its top; on the long page, that's scrolled to.
  let body: HTMLElement | undefined = $state();
  $effect(() => {
    const id = ui.settings;
    if (!body || !id) return;
    if (beside) body.scrollTop = 0;
    else body.querySelector(`[data-section="${id}"]`)?.scrollIntoView({ block: 'start' });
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

  async function signOut() {
    busy = true;
    await session.signOut();
  }
</script>

{#snippet tasks()}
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
  <ListRow>
    Expand subtasks by default
    {#snippet description()}Off, a task shows how many of its subtasks are done, and its arrow shows them.{/snippet}
    {#snippet end()}
      <Switch
        aria-label="Expand subtasks by default"
        bind:checked={() => expandSubtasksOf(session.replica), (on) => setExpandSubtasks(session.replica, on)}
      />
    {/snippet}
  </ListRow>
{/snippet}

{#snippet areas()}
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
{/snippet}

{#snippet day()}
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
{/snippet}

{#snippet theme()}
  <ListRow>
    Theme color
    {#snippet description()}One color for the whole app, on every device. An area or a topic with a color of its own changes it while it's open.{/snippet}
    {#snippet end()}
      <AccentPicker
        label="Theme color"
        hideLabel
        value={themeColorOf(session.replica)}
        onchange={(color) => setThemeColor(session.replica, color)}
      />
    {/snippet}
  </ListRow>
{/snippet}

{#snippet archive()}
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
{/snippet}

{#snippet device()}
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
{/snippet}

{#snippet spaces()}<SpacesSettings {screen} />{/snippet}

{#snippet newSpace()}
  {#if screen.spaces.length}<Button size="sm" onclick={() => (ui.newSpace = true)}>New space</Button>{/if}
{/snippet}

{#snippet section(id: SettingsSection, rows: Snippet, actions?: Snippet)}
  {#if !beside || ui.settings === id}
    <section aria-label={TITLES[id].title} data-section={id}>
      <Subhead title={TITLES[id].title} {actions} />
      <ul>{@render rows()}</ul>
    </section>
  {/if}
{/snippet}

<main class="settings" class:beside aria-label="Settings" tabindex="-1" bind:this={page} bind:clientWidth={width}>
  <PageHeader title="Settings" sticky back={() => (ui.settings = null)} />
  <div class="panes">
    {#if beside}
      <NavSection label="Sections" class="names">
        {#each sections as id (id)}
          <NavItem label={TITLES[id].title} active={ui.settings === id} onclick={() => (ui.settings = id)}>
            {#snippet icon(active)}<Icon name={TITLES[id].icon} size="xl" filled={active} />{/snippet}
          </NavItem>
        {/each}
      </NavSection>
    {/if}
    <div class="body" bind:this={body}>
      {@render section('spaces', spaces, newSpace)}
      {@render section('tasks', tasks)}
      {@render section('areas', areas)}
      {@render section('day', day)}
      {@render section('theme', theme)}
      {@render section('archive', archive)}
      {@render section('device', device)}
    </div>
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

  /* The names stay put while a section scrolls beside them. */
  .beside {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .beside .panes {
    flex: 1;
    display: flex;
    min-height: 0;
  }

  .panes :global(.names) {
    flex: none;
    width: 240px;
    padding: var(--mica-space-3);
    overflow-y: auto;
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-6);
    padding: var(--mica-space-4) 0 var(--mica-space-8);
  }

  .beside .body {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
  }

  section {
    max-width: 760px;
    /* Clear of the bar that stays over the top of the long page. */
    scroll-margin-top: calc(var(--mica-header-height) + var(--mica-space-6));
  }

  .body :global(.mica-subhead) {
    padding: 0 var(--mica-space-4) var(--mica-space-1);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0 var(--mica-space-4);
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

  /* A space's button and menu are small enough to stay beside its name. */
  .body :global(.mica-list-row.space) {
    flex-wrap: nowrap;
  }

  .body :global(.mica-list-row-description) {
    white-space: normal;
  }

  .body :global(.mica-list-row-end) {
    margin-left: 0;
    /* No wider than the row, so the theme's colors go onto a second line on a phone. */
    max-width: 100%;
    padding-block: var(--mica-space-2);
  }

  .body :global(.days) {
    width: 7rem;
  }

  .warn {
    color: var(--mica-on-surface-variant);
  }
</style>
