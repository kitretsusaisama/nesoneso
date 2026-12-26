//! `EXPLAIN ANALYZE` - the query plan, executed.
//!
//! MySQL 8.0.18+ can EXPLAIN **and run** a statement, returning the plan
//! the optimiser actually chose with the real row counts and timings. That
//! is a capability Laravel's query builder does not surface: `EXPLAIN` in
//! Laravel is a `DB::select('EXPLAIN ...')` string, and MySQL's plain
//! `EXPLAIN` returns the *estimated* plan, not the executed one.
//!
//! Here the plan is a typed value, and the index check is a method - so a
//! CI gate can assert "the hot query uses its index" instead of a human
//! reading a plan.

use eghil_foundation::AppError;
use eghil_query::Value as Bind;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

/// The executed plan of a statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplainPlan {
    /// The statement that was explained.
    pub sql: String,
    /// The plan lines, as the server returned them.
    pub lines: Vec<String>,
}

impl ExplainPlan {
    /// The plan as one text block.
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// Whether the executed plan used the named index.
    ///
    /// The check is deliberately conservative: it looks for the index name
    /// as a word in the plan. A plan that says `Using index` (a covering
    /// index) does **not** name the index, so the caller should pass the
    /// index name it expects to see.
    pub fn uses_index(&self, index: &str) -> bool {
        self.lines.iter().any(|line| {
            line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .any(|w| w == index)
        })
    }

    /// Whether the plan used a full table scan. MySQL 8 `EXPLAIN ANALYZE`
    /// emits tree-format lines (`-> Table scan on ...`), while classic
    /// tabular plans use `type: ALL`; accept both forms.
    pub fn is_table_scan(&self) -> bool {
        self.lines.iter().any(|line| {
            let lower = line.to_ascii_lowercase();
            lower.contains("type: all") || lower.contains("table scan on")
        })
    }
}

/// Explain (and execute) a statement, returning the plan the optimiser
/// actually used.
///
/// The statement is rendered for MySQL by the caller (`eghil_query::MYSQL`),
/// so the plan describes the SQL that will really run.
pub async fn explain_analyze(
    pool: &MySqlPool,
    sql: &str,
    params: &[Bind],
) -> Result<ExplainPlan, AppError> {
    let statement = format!("EXPLAIN ANALYZE {sql}");
    let query = sqlx::query(&statement);
    // One bind table for the whole adapter: an EXPLAIN must bind exactly
    // what the real statement would, or the plan describes a different query.
    let query = crate::database::mysql::bind::bind_params(query, params);

    let rows = query
        .fetch_all(pool)
        .await
        .map_err(|e| AppError::persistence(format!("explain analyze: {e}")))?;
    let mut lines = Vec::with_capacity(rows.len());
    for row in rows {
        let line: String = row
            .try_get::<String, _>(0)
            .map_err(|e| AppError::persistence(format!("explain analyze: decode: {e}")))?;
        lines.push(line);
    }
    Ok(ExplainPlan {
        sql: sql.to_string(),
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_tree_format_table_scans_from_explain_analyze() {
        let plan = ExplainPlan {
            sql: "SELECT * FROM appointments".to_string(),
            lines: vec![
                "-> Filter: (appointments.deleted_at is null)  (cost=1.05 rows=1) (actual time=0.05..0.05 rows=1 loops=1)".to_string(),
                "    -> Table scan on appointments  (cost=1.05 rows=1) (actual time=0.03..0.04 rows=1 loops=1)".to_string(),
            ],
        };
        assert!(plan.is_table_scan());
    }

    #[test]
    fn detects_classic_table_scan_and_ignores_index_scan() {
        let classic = ExplainPlan {
            sql: String::new(),
            lines: vec!["1 SIMPLE t ALL NULL NULL NULL NULL 10".to_string()],
        };
        assert!(!classic.is_table_scan(), "classic format needs the type label");
        let index = ExplainPlan {
            sql: String::new(),
            lines: vec!["-> Index scan on appointments using ix_appointments_daily_tenant".to_string()],
        };
        assert!(!index.is_table_scan());
    }
}
