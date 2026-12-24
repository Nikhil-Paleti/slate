<script lang="ts" module>
  /** One way to group a page's rows. */
  export interface Grouping {
    value: string;
    label: string;
  }
</script>

<script lang="ts">
  // The end of the bar: what the page's rows are grouped by, named on the
  // button.
  import { Button, Icon, Menu, type MenuItem } from 'mica';

  let { groupings, value, onchange }: { groupings: Grouping[]; value: string; onchange: (value: string) => void } = $props();
  const items = $derived<MenuItem[]>([
    { heading: 'Group by' },
    ...groupings.map((g) => ({ label: g.label, radio: true, checked: g.value === value, onselect: () => onchange(g.value) })),
  ]);
</script>

<Menu label="Group" {items} align="end">
  {#snippet trigger(props)}
    <Button {...props as object} size="sm" variant="ghost">
      Group: {groupings.find((g) => g.value === value)?.label}
      <Icon name="chevron-down" />
    </Button>
  {/snippet}
</Menu>
