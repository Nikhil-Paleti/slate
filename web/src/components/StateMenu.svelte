<script lang="ts">
  // The state a topic or an area is in, on a button under its page's title
  // that changes it. A closed one says so, with Reopen beside it.
  import { Badge, Button, Icon, Menu, type MenuItem } from 'mica';

  let {
    state,
    items,
    onreopen,
  }: {
    /** Its name: "Active". */
    state: string;
    items: MenuItem[];
    /** Set while it's closed. */
    onreopen?: () => void;
  } = $props();
</script>

{#if onreopen}
  <span class="closed">
    <Badge color="gray" variant="soft">Closed</Badge>
    <Button size="sm" variant="ghost" onclick={onreopen}>Reopen</Button>
  </span>
{:else}
  <Menu label="State" {items}>
    {#snippet trigger(props)}
      <Button {...props as object} size="sm" variant="ghost" label="State: {state}">{state}<Icon name="chevron-down" /></Button>
    {/snippet}
  </Menu>
{/if}

<style>
  .closed {
    display: inline-flex;
    align-items: center;
    gap: var(--mica-space-1);
    /* The buttons' words sit in from their edge; the badge has to be told. */
    padding-left: var(--mica-space-3);
  }
</style>
