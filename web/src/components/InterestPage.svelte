<script lang="ts">
  // One interest's own page: its name and why it matters at the top, with
  // Interests to go back to the list, then its state, this week's hours
  // against its budget and the last 8 weeks, then its description. Edit opens
  // its settings beside it.
  import { Badge, Button, CapacityMeter, IconChip, PageHeader, Sparkbars, iconPath } from 'mica';
  import { STATE_NAMES, budgetIn, editInterest, hoursText, interestHue } from '../lib/interests';
  import Description from './Description.svelte';
  import type { Screen } from '../lib/screen.svelte';
  import type { Interest } from '../lib/types';

  let { screen, interest, phone = false }: { screen: Screen; interest: Interest; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const f = $derived(screen.interestFacts.get(interest.id));
  const budget = $derived(budgetIn(interest, screen.space ?? 'all'));
  const glyph = $derived(interest.icon && iconPath(interest.icon) ? interest.icon : undefined);
</script>

<main class="interest-page" data-interest={interest.id}>
  <PageHeader
    title={interest.name}
    description={interest.why || undefined}
    breadcrumb={[{ label: 'Interests', onclick: () => ui.showInterests() }]}
  >
    {#snippet icon()}
      <IconChip icon={glyph} color={interestHue(interest)} size="sm">
        {#if !glyph}{interest.name.trim().slice(0, 1).toUpperCase()}{/if}
      </IconChip>
    {/snippet}
    {#snippet actions()}
      <Button size="sm" variant="ghost" onclick={() => (ui.editingInterest = true)}>Edit</Button>
    {/snippet}
    {#snippet below()}
      <div class="week">
        <Badge variant="outline" size="sm" color={interest.state === 'active' ? 'green' : 'gray'}>{STATE_NAMES[interest.state]}</Badge>
        <CapacityMeter
          class="meter"
          label="This week"
          value={f?.weekMs ?? 0}
          limit={budget}
          color={interestHue(interest)}
          format={hoursText}
        />
        <Sparkbars
          values={f?.weeks ?? []}
          limit={budget}
          label="Hours on {interest.name}, last 8 weeks"
          color={interestHue(interest)}
          format={hoursText}
        />
      </div>
      {#if f?.quietDays}<p class="quiet">Nothing in {f.quietDays} days</p>{/if}
    {/snippet}
  </PageHeader>
  <div class="body" class:phone>
    <Description
      text={interest.notes}
      placeholder="What it is, in Markdown"
      onsave={(notes) => editInterest(screen.session.replica, interest, { notes })}
    />
  </div>
</main>

<style>
  .interest-page {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: auto;
  }

  .week {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--mica-space-4);
  }

  .week :global(.meter) {
    flex: 1;
    min-width: 200px;
    max-width: 360px;
  }

  .quiet {
    margin: var(--mica-space-1) 0 0;
    color: var(--mica-warn-text);
    font-size: var(--mica-font-size-sm);
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
    padding: var(--mica-space-3) var(--mica-space-4) var(--mica-space-6);
  }
</style>
