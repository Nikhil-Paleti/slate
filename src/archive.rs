//! What counts as archived. A task or note is archived when it is itself,
//! or its project is, or its parent task is (subtasks go with their
//! parent), or the interest it belongs to is. A project is archived when
//! it is itself or its interest is. Archived work drops out of everyday
//! lists but stays editable, searchable and counted.

/// SQL that is true when the task `t` (a table alias) is archived, by
/// itself or by its home.
pub fn task_sql(t: &str) -> String {
    format!(
        "({t}.archived_at IS NOT NULL
          OR EXISTS (SELECT 1 FROM projects ap
                     WHERE ap.id = {t}.project_id AND ap.archived_at IS NOT NULL)
          OR EXISTS (SELECT 1 FROM tasks at
                     LEFT JOIN projects atp ON atp.id = at.project_id
                     WHERE at.id = {t}.parent_id
                       AND (at.archived_at IS NOT NULL OR atp.archived_at IS NOT NULL))
          OR EXISTS (SELECT 1 FROM interests ai
                     WHERE ai.state = 'archived'
                       AND ai.id = coalesce((SELECT aip.interest_id FROM projects aip
                                             WHERE aip.id = {t}.project_id AND aip.deleted = 0),
                                            {t}.interest_id)))"
    )
}

/// SQL that is true when the project `p` (a table alias) is archived, by
/// itself or by its interest.
pub fn project_sql(p: &str) -> String {
    format!(
        "({p}.archived_at IS NOT NULL
          OR EXISTS (SELECT 1 FROM interests ai
                     WHERE ai.id = {p}.interest_id AND ai.state = 'archived'))"
    )
}

/// Which work a list shows: live (the default), archived only, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    Live,
    Archived,
    All,
}

impl Show {
    /// Reads `exclude` (the default), `only` or `include`.
    pub fn parse(s: Option<&str>) -> Result<Self, String> {
        match s.unwrap_or("exclude") {
            "exclude" => Ok(Show::Live),
            "only" => Ok(Show::Archived),
            "include" => Ok(Show::All),
            other => Err(format!(
                "unknown archived {other:?}; use exclude, only or include"
            )),
        }
    }

    /// The condition to add to a WHERE, given the "is archived" SQL.
    pub fn clause(self, archived: &str) -> String {
        match self {
            Show::Live => format!(" AND NOT {archived}"),
            Show::Archived => format!(" AND {archived}"),
            Show::All => String::new(),
        }
    }
}
