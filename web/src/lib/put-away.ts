// Archiving and bringing back from anywhere a task or note shows: its open
// page or panel, its row or card, the E key and the palette all come here,
// so each says the same thing and gives the same Undo.
import { archiveTask, unarchiveTask } from './actions';
import { quoted } from './names';
import type { Screen } from './screen.svelte';
import type { Task } from './types';

/** Archives them, closes the open one if it's among them, and offers Undo. */
export function archive(screen: Screen, tasks: readonly Task[]): void {
  const { ui, session } = screen;
  const r = session.replica;
  const live = tasks.filter((t) => t.archived_at == null);
  if (!live.length) return;
  const ids = live.map((t) => t.id);
  for (const t of live) archiveTask(r, t);
  if (ui.open && ids.includes(ui.open)) {
    // From the page, back to where it was opened from; the side bar just closes.
    if (ui.covered) ui.back();
    else ui.open = null;
  }
  ui.say(`Archived ${live.length === 1 ? quoted(live[0]!) : `${live.length} items`}`, () => {
    for (const id of ids) {
      const t = r.tasks.get(id);
      if (t) unarchiveTask(r, t);
    }
  });
}

/** What E and the button at the top do: archives it, or brings back one archived itself. */
export function toggleArchive(screen: Screen, task: Task): void {
  if (task.archived_at == null) return archive(screen, [task]);
  unarchiveTask(screen.session.replica, task);
  screen.ui.say(`Brought back ${quoted(task)}`);
}
