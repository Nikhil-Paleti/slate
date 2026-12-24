<script lang="ts">
  // How a task repeats, as a row of its details: never, or the repeats that
  // fit its day. By the week, its days are ticked in the same list, which
  // stays open. The second line says when the next one comes, and whether
  // the last one was missed.
  import { Icon, ListRow, Menu, type MenuItem } from 'mica';
  import { missedText, nextTurn, repeatText, ruleOn, setRepeats, turnText, type Repeats } from '../lib/repeat';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';
  import { isClosed, today } from '../lib/view';

  let {
    screen,
    task,
    open = $bindable(false),
    onset,
  }: {
    screen: Screen;
    task: Task;
    open?: boolean;
    onset?: () => void;
  } = $props();
  const now = $derived(today(screen.now));

  function set(rule: Repeats | null) {
    setRepeats(screen.session.replica, task, rule, now);
    onset?.();
  }

  const WEEK = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
  const items = $derived.by<MenuItem[]>(() => {
    const rule = task.repeats;
    const same = (r: Repeats) => JSON.stringify(r) === JSON.stringify(rule);
    // The rule it has stays in the list when this turn was moved off it, beside the one that fits its day now.
    const rules = (['week', 'month', 'year'] as const).flatMap((every): Repeats[] => {
      const fits = ruleOn(every, task.do_on ?? now);
      if (rule?.every !== every) return [fits];
      return every === 'week' || same(fits) ? [rule] : [rule, fits];
    });
    return [
      { label: 'Never', radio: true, checked: !rule, onselect: () => set(null) },
      ...rules.map((r) => ({ label: repeatText(r), radio: true, checked: same(r), keepOpen: r.every === 'week', onselect: () => set(r) })),
      ...(rule?.every === 'week' ? [{ separator: true as const }, { heading: 'Days' }, ...WEEK.map((label, i) => weekday(rule.days, i + 1, label))] : []),
    ];
  });

  function weekday(days: number[], day: number, label: string): MenuItem {
    const on = days.includes(day);
    return {
      label,
      checked: on,
      keepOpen: true,
      // The last day left can't be taken off: Never does that.
      disabled: on && days.length === 1,
      onselect: () => set({ every: 'week', days: on ? days.filter((d) => d !== day) : [...days, day].sort((a, b) => a - b) }),
    };
  }

  const comes = $derived.by(() => {
    const next = isClosed(task) ? null : nextTurn(task);
    return next && [missedText(task), `Next: ${turnText(next, now)}`].filter(Boolean).join('. ');
  });
</script>

<Menu {items} label="Repeats" bind:open>
  {#snippet trigger(props)}
    <ListRow
      size="sm"
      data-row="repeats"
      muted={!task.repeats}
      trigger={{ ...props, 'aria-label': `Repeats: ${task.repeats ? repeatText(task.repeats) : 'never'}${comes ? `. ${comes}` : ''}` }}
      description={comes ? note : undefined}
    >
      {#snippet leading()}<Icon name="repeat" />{/snippet}
      {task.repeats ? repeatText(task.repeats) : 'Pick how often'}
    </ListRow>
  {/snippet}
</Menu>
{#snippet note()}{comes}{/snippet}
