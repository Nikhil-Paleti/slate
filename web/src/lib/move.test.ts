import { describe, expect, it } from 'vitest';
import { currentChoice, moveTask, projectChoices, spaceChoices } from './move';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';

function replica() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  r.edit('space', 'w', { name: 'Work', key: 'WRK', position: 'a' });
  r.edit('space', 'p', { name: 'Personal', key: 'PER', position: 'b' });
  r.edit('project', 'launch', { space_id: 'w', name: 'Launch', status: 'active', position: 'a' });
  r.edit('project', 'old', { space_id: 'w', name: 'Old', status: 'done', position: 'b' });
  r.edit('project', 'garden', { space_id: 'p', name: 'Garden', status: 'active', position: 'a' });
  r.edit('label', 'bug', { space_id: 'w', name: 'bug' });
  r.edit('label', 'any', { space_id: null, name: 'any' });
  r.edit('task', 't', { space_id: 'w', title: 'Ship it', project_id: 'launch', labels: ['bug', 'any'] });
  r.edit('task', 'kid', { space_id: 'w', title: 'Part', parent_id: 't' });
  return r;
}

describe('the move pickers', () => {
  it('lists the other spaces', () => {
    const r = replica();
    expect(spaceChoices(r, r.tasks.get('t')!).map((c) => c.label)).toEqual(['Personal']);
  });

  it('lists no project, open projects here, then other spaces’ projects, starting on the current one', () => {
    const r = replica();
    const t = r.tasks.get('t')!;
    const choices = projectChoices(r, t);
    expect(choices.map((c) => c.label)).toEqual(['No project', 'Launch', 'Garden · Personal']);
    expect(currentChoice(choices, t)).toBe(choices[1]!.value);
  });
});

describe('moveTask', () => {
  it('moves to a project in the same space and keeps the rest', () => {
    const r = replica();
    r.edit('project', 'beta', { space_id: 'w', name: 'Beta', status: 'active', position: 'c' });
    expect(moveTask(r, r.tasks.get('t')!, { space: 'w', project: 'beta' })).toBe('Moved to Beta.');
    const t = r.tasks.get('t')!;
    expect([t.space_id, t.project_id, t.labels]).toEqual(['w', 'beta', ['bug', 'any']]);
  });

  it('takes a task out of its project', () => {
    const r = replica();
    expect(moveTask(r, r.tasks.get('t')!, { space: 'w', project: null })).toBe('Took it out of its project.');
    expect(r.tasks.get('t')!.project_id).toBeNull();
  });

  it('moves to a project in another space with its subtasks, and says which labels came off', () => {
    const r = replica();
    expect(moveTask(r, r.tasks.get('t')!, { space: 'p', project: 'garden' })).toBe(
      'Moved to Garden in Personal. Its label from the old space came off.',
    );
    const t = r.tasks.get('t')!;
    expect([t.space_id, t.project_id, t.labels]).toEqual(['p', 'garden', ['any']]);
    expect(r.tasks.get('kid')!.space_id).toBe('p');
  });

  it('does nothing when the task is already there', () => {
    const r = replica();
    expect(moveTask(r, r.tasks.get('t')!, { space: 'w', project: 'launch' })).toBeNull();
  });
});
