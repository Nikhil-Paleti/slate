import { describe, expect, it } from 'vitest';
import { taskColumns } from './TaskRow.svelte';

describe('task list columns', () => {
  it('leaves out the Project column when no row has a project', () => {
    expect(taskColumns(new Set()).map((c) => c.id)).not.toContain('project');
    expect(taskColumns(new Set(['project'])).map((c) => c.id)).toContain('project');
  });

  it('always keeps the title and due columns', () => {
    const ids = taskColumns(new Set()).map((c) => c.id);
    expect(ids).toContain('title');
    expect(ids).toContain('due');
  });
});
