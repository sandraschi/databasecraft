//! Access relationships as `FOREIGN KEY` clauses, and the targets of linked tables.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use crate::access_import::{access_err, ImportReport, IssueLevel, LinkedTable};
use crate::access_schema::{index_columns, list, qi, Names, TablePlan};
use crate::StoreError;
use jetdb::{
    index_flags, index_type, relationship_flags, CatalogEntry, ObjectType, PageReader, TableDef,
    Value,
};
use std::collections::HashSet;

/// Turn enforced relationships into `FOREIGN KEY` clauses.
pub(crate) fn add_relationships(
    reader: &mut PageReader,
    catalog: &[CatalogEntry],
    plans: &mut [TablePlan],
    names: &mut Names,
    report: &mut ImportReport,
) -> Result<(), StoreError> {
    /// Jet's "set the child's key to Null on delete" flag.
    const CASCADE_NULL: u32 = 0x2000;
    let relationships = jetdb::read_relationships_in(reader, catalog).map_err(access_err)?;
    for rel in relationships {
        if rel.name.starts_with("MSys") || rel.from_table.starts_with("MSys") {
            continue;
        }
        let from: Vec<&str> = rel.columns.iter().map(|c| c.from_column.as_str()).collect();
        let to: Vec<&str> = rel.columns.iter().map(|c| c.to_column.as_str()).collect();
        let what = format!(
            "relationship {} ({}) to {} ({})",
            rel.from_table,
            from.join(", "),
            rel.to_table,
            to.join(", ")
        );
        if !rel.has_referential_integrity() {
            report.issue(
                IssueLevel::Skipped,
                &rel.name,
                format!("{what}: Access does not enforce it either"),
            );
            continue;
        }
        let find = |name: &str| {
            plans
                .iter()
                .position(|p| p.def.name.eq_ignore_ascii_case(name))
        };
        let (Some(child), Some(parent)) = (find(&rel.from_table), find(&rel.to_table)) else {
            report.issue(
                IssueLevel::Skipped,
                &rel.name,
                format!("{what}: one of the tables is not in this file"),
            );
            continue;
        };
        if !has_unique_key(&plans[parent].def, &to) {
            report.issue(
                IssueLevel::Skipped,
                &rel.name,
                format!("{what}: the parent columns are not a unique key"),
            );
            continue;
        }
        let mut clause = format!(
            "FOREIGN KEY ({}) REFERENCES {} ({})",
            list(&from),
            qi(&plans[parent].name),
            list(&to)
        );
        if rel.flags & relationship_flags::CASCADE_UPDATE != 0 {
            clause.push_str(" ON UPDATE CASCADE");
        }
        if rel.flags & relationship_flags::CASCADE_DELETE != 0 {
            clause.push_str(" ON DELETE CASCADE");
        } else if rel.flags & CASCADE_NULL != 0 {
            clause.push_str(" ON DELETE SET NULL");
        }
        plans[child].constraints.push(clause);
        if let Some(sql) = key_index_sql(&plans[child], &from, names) {
            plans[child].index_sql.push(sql);
        }
        report.relationships += 1;
    }
    Ok(())
}

/// An index for the child side of a relationship, unless a key or index starts with
/// those columns. Access keeps one internally; without it joins and cascades scan.
fn key_index_sql(plan: &TablePlan, columns: &[&str], names: &mut Names) -> Option<String> {
    let covered = plan.def.indexes.iter().any(|i| {
        let have = index_columns(&plan.def, i);
        have.len() >= columns.len()
            && have
                .iter()
                .zip(columns)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
    });
    if covered {
        return None;
    }
    let name = names.claim(&format!("idx_{}_{}", plan.name, columns.join("_")));
    Some(format!(
        "CREATE INDEX {} ON {} ({});",
        qi(&name),
        qi(&plan.name),
        list(columns)
    ))
}

fn has_unique_key(def: &TableDef, columns: &[&str]) -> bool {
    let set = |names: &[&str]| -> HashSet<String> {
        names.iter().map(|n| n.to_ascii_lowercase()).collect()
    };
    let wanted = set(columns);
    def.indexes.iter().any(|i| {
        (i.index_type == index_type::PRIMARY || i.flags & index_flags::UNIQUE != 0)
            && set(&index_columns(def, i)) == wanted
    })
}

/// Linked tables and where they point. The library leaves the target out, so this
/// reads the catalog table itself.
pub(crate) fn linked_tables(
    reader: &mut PageReader,
    report: &mut ImportReport,
) -> Result<Vec<LinkedTable>, StoreError> {
    let def = jetdb::read_table_def(reader, "MSysObjects", jetdb::format::CATALOG_PAGE)
        .map_err(access_err)?;
    let rows = jetdb::read_table_rows(reader, &def).map_err(access_err)?;
    let at = |name: &str| def.columns.iter().position(|c| c.name == name);
    let mut out = Vec::new();
    for row in rows.rows {
        let text = |name: &str| match at(name).map(|i| &row[i]) {
            Some(Value::Text(s)) => s.clone(),
            _ => String::new(),
        };
        let linked = match at("Type").map(|i| &row[i]) {
            Some(Value::Int(t)) => [
                ObjectType::LinkedTable as i32,
                ObjectType::LinkedOdbcTable as i32,
            ]
            .contains(&i32::from(*t)),
            _ => false,
        };
        if !linked {
            continue;
        }
        let database = text("Database");
        let source = if database.is_empty() {
            without_password(&text("Connect"))
        } else {
            database
        };
        let table = LinkedTable {
            name: text("Name"),
            source,
            source_table: text("ForeignName"),
        };
        report.issue(
            IssueLevel::Skipped,
            &table.name,
            format!(
                "linked table: its data is in '{}', table '{}'",
                table.source, table.source_table
            ),
        );
        out.push(table);
    }
    Ok(out)
}

/// An ODBC connect string without `PWD=` / `Password=`.
fn without_password(connect: &str) -> String {
    connect
        .split(';')
        .filter(|part| {
            let key = part.split('=').next().unwrap_or("").trim();
            !key.eq_ignore_ascii_case("pwd") && !key.eq_ignore_ascii_case("password")
        })
        .collect::<Vec<_>>()
        .join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_table_passwords_are_removed() {
        assert_eq!(
            without_password("ODBC;DSN=erp;UID=app;PWD=geheim;DATABASE=erp"),
            "ODBC;DSN=erp;UID=app;DATABASE=erp"
        );
    }
}
