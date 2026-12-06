import { describe, expect, it } from 'vitest';
import {
  addSubIssue,
  createProject,
  moveCard,
  moveToSpace,
  rename,
  setProjectStatus,
  toggleLabel,
} from './actions';
import { boardColumns, visible } from './view';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';

function replica() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  r.edit('space', 'w', { key: 'WRK' });
  r.edit('space', 'p', { key: 'PER' });
  r.edit('label', 'bug', { space_id: 'w', name: 'bug' });
  r.edit('label', 'any', { space_id: null, name: 'any' });
  r.edit('issue', 'i', { space_id: 'w', title: 'Parent', project_id: 'proj', labels: ['bug', 'any'] });
  return r;
}

describe('actions', () => {
  it('moves an issue and its sub-issues, dropping what belonged to the old space', () => {
    const r = replica();
    const kid = addSubIssue(r, r.issues.get('i')!, 'Kid')!;
    moveToSpace(r, r.issues.get('i')!, 'p');
    for (const id of ['i', kid]) {
      const x = r.issues.get(id)!;
      expect(x.space_id).toBe('p');
      expect(x.project_id).toBeNull();
    }
    expect(r.issues.get('i')!.labels).toEqual(['any']);
    // space_id goes first so the server sees the new space before the rest.
    expect(r.outbox.filter((c) => c.id === 'i').slice(-3).map((c) => c.field)).toEqual([
      'space_id',
      'project_id',
      'labels',
    ]);
  });

  it('makes sub-issues only one level deep', () => {
    const r = replica();
    const kid = addSubIssue(r, r.issues.get('i')!, '  Kid  ')!;
    expect(r.issues.get(kid)).toMatchObject({ title: 'Kid', parent_id: 'i', space_id: 'w', project_id: 'proj' });
    expect(addSubIssue(r, r.issues.get(kid)!, 'Grandkid')).toBeNull();
    expect(addSubIssue(r, r.issues.get('i')!, '   ')).toBeNull();
  });

  it('skips edits that change nothing', () => {
    const r = replica();
    const before = r.outbox.length;
    rename(r, r.issues.get('i')!, ' Parent ');
    expect(r.outbox.length).toBe(before);
    toggleLabel(r, r.issues.get('i')!, 'bug');
    expect(r.issues.get('i')!.labels).toEqual(['any']);
  });

  it('drops a card into another column and place', () => {
    const r = replica();
    r.edit('issue', 'a', { space_id: 'w', title: 'a', priority: 2 });
    r.edit('issue', 'b', { space_id: 'w', title: 'b', priority: 2 });
    const all = () => [...r.issues.values()];
    let high = boardColumns(all(), 'priority')[1]!;
    moveCard(r, high, r.issues.get('i')!, 1);
    high = boardColumns(all(), 'priority')[1]!;
    expect(high.issues.map((i) => i.id)).toEqual(['a', 'i', 'b']);
    expect(r.issues.get('i')!.priority).toBe(2);
  });
});

describe('projects', () => {
  it('adds a project at the end of its space and sets its status', () => {
    const r = replica();
    const a = createProject(r, 'w', ' Launch ', [])!;
    const b = createProject(r, 'w', 'Hiring', visible(r.projects.values(), 'w'))!;
    expect(createProject(r, 'w', '  ', [])).toBeNull();
    expect(visible(r.projects.values(), 'w').map((p) => p.name)).toEqual(['Launch', 'Hiring']);
    expect(r.projects.get(a)!.status).toBe('active');
    setProjectStatus(r, r.projects.get(b)!, 'paused');
    expect(r.projects.get(b)!.status).toBe('paused');
  });
});
