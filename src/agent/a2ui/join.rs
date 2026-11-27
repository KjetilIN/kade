//! A `join_path` component's contents: the shortest foreign-key path
//! between two tables, from the schema, as the diagram would light it up.

use crate::db::schema::{
    describe_hop, join_paths, resolve_tables, table_key, to_join_path, JoinPath, SchemaSnapshot,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinView {
    /// The table keys along the path, start to end.
    pub tables: Vec<String>,
    /// One line per hop, e.g. `orders.customer_id → customers.id`.
    pub hops: Vec<String>,
    pub path: JoinPath,
}

pub fn join_view(snapshot: &SchemaSnapshot, from: &str, to: &str) -> Result<JoinView, String> {
    let resolve = |name: &str| match resolve_tables(snapshot, name).as_slice() {
        [(schema, info)] => Ok(table_key(schema, &info.name)),
        _ => Err(format!("There's no table named {name}.")),
    };
    let (from, to) = (resolve(from)?, resolve(to)?);
    let paths = join_paths(snapshot, &from, &to);
    let best = paths
        .first()
        .ok_or_else(|| format!("No foreign-key path connects {from} and {to}."))?;
    let path = to_join_path(best);
    Ok(JoinView {
        tables: path.tables.clone(),
        hops: best.iter().map(describe_hop).collect(),
        path,
    })
}
