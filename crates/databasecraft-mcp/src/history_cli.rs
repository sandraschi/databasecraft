//! Arguments of `databasecraft-cli history <op>`.

use databasecraft_core::history::HistoryQuery;
use serde_json::{Map, Value};

#[derive(clap::Subcommand)]
pub enum HistoryOp {
    /// Branches, the current one, and what is not committed yet
    Branches,
    /// Commits, newest first
    Log {
        /// Commit, branch or tag to start from (default: the current branch)
        #[arg(long)]
        at: Option<String>,
        /// Only commits that changed this table
        #[arg(long)]
        table: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
    },
    /// Changed tables between two versions, or with --table the changed rows
    Diff {
        /// Older side (default: HEAD)
        #[arg(long)]
        from: Option<String>,
        /// Newer side (default: WORKING, the uncommitted state)
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        table: Option<String>,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        offset: Option<usize>,
    },
    /// Every change of one row, and who last changed each cell
    Row {
        table: String,
        /// Primary key as column=value; repeat for a key of several columns
        #[arg(long, required = true)]
        key: Vec<String>,
    },
    /// A table as it was at a commit, branch or date (2026-12-23 is the end of that day)
    AsOf {
        table: String,
        at: String,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        offset: Option<usize>,
    },
}

impl HistoryOp {
    pub fn into_query(self) -> Result<HistoryQuery, String> {
        Ok(match self {
            Self::Branches => HistoryQuery::Branches,
            Self::Log { at, table, limit } => HistoryQuery::Log { at, table, limit },
            Self::Diff {
                from,
                to,
                table,
                limit,
                offset,
            } => HistoryQuery::Diff {
                from,
                to,
                table,
                limit,
                offset,
            },
            Self::Row { table, key } => {
                let mut map = Map::new();
                for part in key {
                    let (column, value) = part
                        .split_once('=')
                        .ok_or_else(|| format!("--key wants column=value, not '{part}'"))?;
                    map.insert(column.to_string(), Value::String(value.to_string()));
                }
                HistoryQuery::Row { table, key: map }
            }
            Self::AsOf {
                table,
                at,
                limit,
                offset,
            } => HistoryQuery::AsOf {
                table,
                at,
                limit,
                offset,
            },
        })
    }
}
