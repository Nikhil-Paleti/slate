<script lang="ts">
  // One interest's own page: its name and why it matters at the top, with
  // Interests to go back to the list. Edit opens its settings beside it.
  import { Button, IconChip, PageHeader, iconPath } from 'mica';
  import { interestHue } from '../lib/interests';
  import type { Screen } from '../lib/screen.svelte';
  import type { Interest } from '../lib/types';

  let { screen, interest, phone = false }: { screen: Screen; interest: Interest; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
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
  </PageHeader>
  <div class="body" class:phone></div>
</main>

<style>
  .interest-page {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: auto;
  }

  .body {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
    padding: var(--mica-space-3) var(--mica-space-4) var(--mica-space-6);
  }
</style>
