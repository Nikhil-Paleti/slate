// The live figures the screens draw from: the session's data, filtered and
// grouped by what the Ui says is showing. Everything here is $derived, so
// it reruns only when the rows or the choices it reads change.

import { SvelteSet } from 'svelte/reactivity';
import { checklistCounts, itemsOf } from './checklist';
import { activeHabits, habitDay, habitStats, type Stats } from './habits';
import type { AgentEdit } from './persist';
import type { Session } from './session.svelte';
import { entriesOf, issueTimes, projectTimes, runningEntry, type IssueTime } from './time';
import type { CheckItem, Habit, Issue, Label, Project, Space, TimeEntry } from './types';
import type { Ui } from './ui.svelte';
import {
  VIEW_NAMES,
  agentMarks,
  boardColumns,
  deletedSpaces,
  groupIssues,
  isClosed,
  issueKey,
  issuesIn,
  projectProgress,
  sortedSpaces,
  subProgress,
  visible,
  type Column,
  type Group,
  type Progress,
  type SpaceChoice,
  type ViewName,
} from './view';

export class Screen {
  readonly session: Session;
  readonly ui: Ui;

  /** Ticks every minute so "Today" and "2m ago" stay right. */
  now = $state(new Date());

  readonly spaces = $derived.by(() => sortedSpaces(this.session.replica.spaces.values()));

  /** The space showing: the saved choice if it still exists, else the first. */
  readonly space = $derived.by<SpaceChoice | null>(() => {
    const chosen = this.ui.space;
    if (chosen === 'all') return 'all';
    if (chosen && this.spaces.some((s) => s.id === chosen)) return chosen;
    return this.spaces[0]?.id ?? null;
  });

  readonly spaceName = $derived.by(() =>
    this.space === 'all' ? 'All' : (this.spaces.find((s) => s.id === this.space)?.name ?? ''),
  );

  readonly marks = $derived.by<Map<string, AgentEdit[]>>(() =>
    agentMarks(this.session.replica.agentEdits.values()),
  );

  readonly projects = $derived.by<Project[]>(() =>
    this.space ? visible(this.session.replica.projects.values(), this.space) : [],
  );

  readonly project = $derived.by(() =>
    this.ui.project ? (this.session.replica.projects.get(this.ui.project) ?? null) : null,
  );

  /** Live issues, in the space showing. */
  readonly spaceIssues = $derived.by<Issue[]>(() =>
    this.space
      ? issuesIn(
          this.session.replica.issues.values(),
          this.space,
          'all',
          this.marks,
          this.now,
          deletedSpaces(this.session.replica.spaces.values()),
        )
      : [],
  );

  readonly issues = $derived.by<Issue[]>(() => {
    const p = this.project;
    if (p) return this.spaceIssues.filter((i) => i.project_id === p.id);
    return issuesIn(this.spaceIssues, 'all', this.ui.view, this.marks, this.now);
  });

  /**
   * Why the list is empty, when it is: still loading, nothing added yet,
   * nothing in this view though there's work elsewhere, or all of it done.
   */
  readonly empty = $derived.by<'loading' | 'none' | 'filtered' | 'done' | null>(() => {
    if (this.issues.length) return null;
    if (!this.session.loaded) return 'loading';
    if (this.project || this.ui.view === 'all' || !this.spaceIssues.length) return 'none';
    if (this.ui.view !== 'agents' && this.spaceIssues.every(isClosed)) return 'done';
    return 'filtered';
  });

  /** Parents whose sub-issues are folded away in the list. Not saved: every parent opens unfolded. */
  readonly folded = new SvelteSet<string>();

  readonly groups = $derived.by<Group[]>(() =>
    groupIssues(this.issues, this.ui.groupBy, this.ui.subtasks, this.folded),
  );

  readonly columns = $derived.by<Column[]>(() => boardColumns(this.issues, this.ui.groupBy, this.ui.subtasks));

  /** Issue ids in reading order, for J and K: down the list, or column by column. */
  readonly order = $derived.by<string[]>(() =>
    this.ui.layout === 'board'
      ? this.columns.flatMap((c) => c.issues.map((i) => i.id))
      : this.groups.flatMap((g) => g.rows.map((r) => r.issue.id)),
  );

  readonly title = $derived.by(() => (this.project ? this.project.name : VIEW_NAMES[this.ui.view]));

  /** Sidebar counts: open issues for All, the rest as they are. */
  readonly counts = $derived.by<Record<ViewName, number>>(() => {
    const count = (v: ViewName) => issuesIn(this.spaceIssues, 'all', v, this.marks, this.now).length;
    return {
      all: this.spaceIssues.filter((i) => !isClosed(i)).length,
      in_progress: count('in_progress'),
      due_soon: count('due_soon'),
      agents: count('agents'),
    };
  });

  readonly projectProgress = $derived.by<Map<string, Progress>>(() =>
    new Map(this.projects.map((p) => [p.id, projectProgress(p, this.spaceIssues)])),
  );

  /** Checklist items done out of all, by issue id. */
  readonly checklists = $derived.by<Map<string, Progress>>(() =>
    checklistCounts(this.session.replica.checkitems.values()),
  );

  /** The one running timer, if any. */
  readonly running = $derived.by<TimeEntry | null>(() => runningEntry(this.session.replica.timeentries.values()));

  /** The issue the running timer is on. */
  readonly runningIssue = $derived.by<Issue | null>(() => {
    const id = this.running?.issue_id;
    const i = id ? this.session.replica.issues.get(id) : undefined;
    return i && !i.deleted ? i : null;
  });

  /** Time by issue id, as of the last minute tick. */
  readonly times = $derived.by<Map<string, IssueTime>>(() =>
    issueTimes(this.session.replica.timeentries.values(), this.session.replica.issues.values(), this.now.getTime()),
  );

  /** Time by project id, as of the last minute tick. */
  readonly projectTimes = $derived.by<Map<string, number>>(() =>
    projectTimes(this.session.replica.timeentries.values(), this.session.replica.issues, this.now.getTime()),
  );

  /** The habit day: today until 4 AM tomorrow. */
  readonly day = $derived.by(() => habitDay(this.now));

  /** Live habits in the space showing, in order. */
  readonly habits = $derived.by<Habit[]>(() =>
    this.space
      ? activeHabits(this.session.replica.habits.values(), this.space === 'all' ? null : this.space)
      : [],
  );

  /** Each habit's streaks as of today. */
  readonly habitStats = $derived.by<Map<string, Stats>>(
    () => new Map(this.habits.map((h) => [h.id, habitStats(this.session.replica, h, this.day)])),
  );

  constructor(session: Session, ui: Ui) {
    this.session = session;
    this.ui = ui;
  }

  /** Starts the minute tick; returns a stop function. */
  tick(): () => void {
    const t = setInterval(() => (this.now = new Date()), 60_000);
    return () => clearInterval(t);
  }

  key(i: Issue): string {
    return issueKey(i, this.session.replica.spaces as ReadonlyMap<string, Space>);
  }

  /** An issue by its "WRK-41" name, in any space. */
  findByKey(key: string): Issue | undefined {
    const m = /^([A-Z][A-Z0-9]{0,4})-(\d+)$/.exec(key);
    if (!m) return undefined;
    const space = this.spaces.find((s) => s.key === m[1]);
    if (!space) return undefined;
    const n = Number(m[2]);
    for (const i of this.session.replica.issues.values()) {
      if (!i.deleted && i.space_id === space.id && i.number === n) return i;
    }
    return undefined;
  }

  /** Labels that can go on an issue: its space's and the shared ones. */
  labelsFor(i: Issue): Label[] {
    return [...this.session.replica.labels.values()]
      .filter((l) => !l.deleted && (l.space_id === null || l.space_id === i.space_id))
      .sort((a, b) => a.name.localeCompare(b.name));
  }

  projectsFor(i: Issue): Project[] {
    return i.space_id ? visible(this.session.replica.projects.values(), i.space_id) : [];
  }

  /** Live sub-issues, in list order. */
  childrenOf(i: Issue): Issue[] {
    return [...this.session.replica.issues.values()]
      .filter((x) => !x.deleted && x.parent_id === i.id)
      .sort((a, b) => (a.position < b.position ? -1 : a.position > b.position ? 1 : a.created - b.created));
  }

  /** An issue's parent, while it's live. */
  parentOf(i: Issue): Issue | undefined {
    const p = i.parent_id ? this.session.replica.issues.get(i.parent_id) : undefined;
    return p && !p.deleted ? p : undefined;
  }

  /** Folds a parent's sub-issues away in the list, or shows them again. */
  fold(id: string, folded: boolean): void {
    if (folded) this.folded.add(id);
    else this.folded.delete(id);
  }

  /**
   * Left and Right on the selected row: Right shows a parent's sub-issues,
   * Left folds them, and Left on a sub-issue selects its parent. False
   * when the key does nothing there.
   */
  foldSelected(key: 'ArrowLeft' | 'ArrowRight'): boolean {
    const id = this.ui.selected;
    const row = id ? this.groups.flatMap((g) => g.rows).find((r) => r.issue.id === id) : undefined;
    if (!row) return false;
    if (row.kids) {
      const fold = key === 'ArrowLeft';
      if (this.folded.has(row.issue.id) === fold) return false;
      this.fold(row.issue.id, fold);
      return true;
    }
    if (row.child && key === 'ArrowLeft' && row.issue.parent_id) {
      this.ui.selected = row.issue.parent_id;
      return true;
    }
    return false;
  }

  labelsOf(i: Issue): Label[] {
    return i.labels.flatMap((id) => {
      const l = this.session.replica.labels.get(id);
      return l && !l.deleted ? [l] : [];
    });
  }

  /** An issue's checklist, in order. */
  checklistOf(i: Issue): CheckItem[] {
    return itemsOf(this.session.replica.checkitems.values(), i.id);
  }

  /** An issue's checklist done out of all, or null with no checklist. */
  checklistProgressOf(i: Issue): Progress | null {
    return this.checklists.get(i.id) ?? null;
  }

  /** An issue's time, or null when none is tracked. */
  timeOf(i: Issue): IssueTime | null {
    return this.times.get(i.id) ?? null;
  }

  /** An issue's time entries, newest first. */
  timeEntriesOf(i: Issue): TimeEntry[] {
    return entriesOf(this.session.replica.timeentries.values(), i.id);
  }

  /** Time on a project's issues, in ms. */
  projectTimeOf(p: Project): number {
    return this.projectTimes.get(p.id) ?? 0;
  }

  progressOf(i: Issue): Progress | null {
    return subProgress(i, this.spaceIssues);
  }

  projectOf(i: Issue): Project | undefined {
    const p = i.project_id ? this.session.replica.projects.get(i.project_id) : undefined;
    return p && !p.deleted ? p : undefined;
  }

  /** The newest agent mark on an issue. */
  markOf(i: Issue): AgentEdit | undefined {
    return this.marks.get(i.id)?.[0];
  }
}
