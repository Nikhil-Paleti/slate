import { describe, expect, it } from 'vitest';
import { taskColumns } from './TaskRow.svelte';

describe('task list columns', () => {
  it('leaves out the Topic column when no row has a topic', () => {
    expect(taskColumns(new Set()).map((c) => c.id)).not.toContain('project');
    expect(taskColumns(new Set(['project'])).map((c) => c.id)).toContain('project');
  });

  it('leaves out every optional column the view leaves empty', () => {
    const ids = taskColumns(new Set(['checklist'])).map((c) => c.id);
    expect(ids).toContain('checklist');
    for (const id of ['labels', 'project', 'subtasks', 'time']) expect(ids).not.toContain(id);
  });

  it('always keeps the title and due columns', () => {
    const ids = taskColumns(new Set()).map((c) => c.id);
    expect(ids).toContain('title');
    expect(ids).toContain('due');
  });

  it('keeps archive at the end of the row, away from the title', () => {
    expect(taskColumns(new Set()).at(-1)?.id).toBe('archive');
    expect(taskColumns(new Set(['labels', 'project', 'time'])).at(-1)?.id).toBe('archive');
  });
});
