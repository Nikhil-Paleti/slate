<script lang="ts" module>
  /** One way to group a page's rows. */
  export interface Grouping {
    value: string;
    label: string;
  }
</script>

<script lang="ts">
  // The end of the bar: what the page's rows are grouped by, named on the
  // button, and whether subtasks sit under their parents.
  import { Button, Icon, Menu, type MenuItem } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import type { SubtaskMode } from '../lib/view';

  let {
    screen,
    groupings,
    value,
    onchange,
  }: { screen: Screen; groupings: Grouping[]; value: string; onchange: (value: string) => void } = $props();
  const ui = $derived(screen.ui);

  const subtasks = (mode: SubtaskMode, label: string): MenuItem => ({
    label,
    radio: true,
    checked: ui.subtasks === mode,
    onselect: () => ((ui.subtasks = mode), ui.save()),
  });
  const items = $derived<MenuItem[]>([
    { heading: 'Group by' },
    ...groupings.map((g) => ({ label: g.label, radio: true, checked: g.value === value, onselect: () => onchange(g.value) })),
    { heading: 'Subtasks' },
    subtasks('nested', 'Under their parent'),
    subtasks('separate', 'On their own'),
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
