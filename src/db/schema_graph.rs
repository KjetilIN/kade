//! Foreign-key graph over a schema snapshot: table lookup by name, the
//! relations into and out of a table, and shortest join paths between two
//! tables. Pure functions, so the agent tools and the diagram share them.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fmt::Write as _;

use crate::db::schema::{ForeignKeyInfo, SchemaInfo, SchemaSnapshot, TableInfo};
use crate::sql::ident::qualified_table_identifier;
use crate::sql::ident::quote_identifier;

/// Shortest paths beyond this many are left out of `join_paths`.
const MAX_PATHS: usize = 5;

/// `schema.table`, the key tables go by everywhere in the diagram.
pub fn table_key(schema: &str, table: &str) -> String {
    format!("{schema}.{table}")
}

/// Every table in the snapshot, paired with its schema's name.
pub fn tables_of(snapshot: &SchemaSnapshot) -> impl Iterator<Item = (&str, &TableInfo)> {
    snapshot.schemas.iter().flat_map(|schema| {
        schema
            .tables
            .iter()
            .map(move |table| (schema.name.as_str(), table))
    })
}

/// Every table named `wanted`, compared case-insensitively against both
/// `table` and `schema.table`. A bare name can match one table per schema.
pub fn resolve_tables<'a>(
    snapshot: &'a SchemaSnapshot,
    wanted: &str,
) -> Vec<(&'a str, &'a TableInfo)> {
    let wanted = wanted.trim();
    tables_of(snapshot)
        .filter(|(schema, table)| {
            table.name.eq_ignore_ascii_case(wanted)
                || table_key(schema, &table.name).eq_ignore_ascii_case(wanted)
        })
        .collect()
}

/// The key of the one table named `wanted`, or a message the model can act
/// on when there is none or the name is ambiguous.
pub fn resolve_table_key(snapshot: &SchemaSnapshot, wanted: &str) -> Result<String, String> {
    match resolve_tables(snapshot, wanted).as_slice() {
        [] => Err(format!(
            "There's no table named `{wanted}`. Run read_schema to see what's available."
        )),
        [(schema, table)] => Ok(table_key(schema, &table.name)),
        several => Err(format!(
            "`{wanted}` matches more than one table ({}); use the schema-qualified name.",
            several
                .iter()
                .map(|(schema, table)| table_key(schema, &table.name))
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// The snapshot with only the tables whose key is in `keys`. Foreign keys
/// are kept as they are, including ones pointing outside the subset.
pub fn subset(snapshot: &SchemaSnapshot, keys: &HashSet<String>) -> SchemaSnapshot {
    SchemaSnapshot {
        schemas: snapshot
            .schemas
            .iter()
            .map(|schema| SchemaInfo {
                name: schema.name.clone(),
                tables: schema
                    .tables
                    .iter()
                    .filter(|table| keys.contains(&table_key(&schema.name, &table.name)))
                    .cloned()
                    .collect(),
            })
            .filter(|schema| !schema.tables.is_empty())
            .collect(),
    }
}

/// One foreign key, seen from the referencing table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation<'a> {
    /// The referencing table.
    pub from: String,
    /// The referenced table.
    pub to: String,
    pub key: &'a ForeignKeyInfo,
}

/// Every foreign key in the snapshot, including keys to tables the role
/// can't see (whose `to` then isn't a table in the snapshot).
pub fn relations(snapshot: &SchemaSnapshot) -> Vec<Relation<'_>> {
    tables_of(snapshot)
        .flat_map(|(schema, table)| {
            table.foreign_keys.iter().map(move |key| Relation {
                from: table_key(schema, &table.name),
                to: table_key(&key.ref_schema, &key.ref_table),
                key,
            })
        })
        .collect()
}

/// The foreign keys that reference `key` from other tables (or itself).
pub fn incoming<'a>(relations: &'a [Relation<'a>], key: &str) -> Vec<&'a Relation<'a>> {
    relations.iter().filter(|rel| rel.to == key).collect()
}

/// `(a, b)` as written in a key's column list.
pub fn column_list(columns: &[String]) -> String {
    format!("({})", columns.join(", "))
}

/// One step of a join path: from `from` to `to` over `key`, which is
/// declared on `from` when `forward` and on `to` otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinHop {
    pub from: String,
    pub to: String,
    pub key_name: String,
    /// Column pairs `(from column, to column)` the join matches on.
    pub columns: Vec<(String, String)>,
    pub forward: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JoinPath {
    /// Table keys in order, from the start table to the end table.
    pub tables: Vec<String>,
    /// `(referencing table, key name)` of each hop, so the diagram can light
    /// up exactly those edges.
    pub edges: Vec<(String, String)>,
    pub sql: String,
}

/// Every shortest join path from `from` to `to` over foreign keys, walking
/// keys in either direction. Several paths come back when there's a tie
/// (e.g. an order joining an address by billing or shipping address), up to
/// `MAX_PATHS`. Empty when the two tables aren't connected.
pub fn join_paths(snapshot: &SchemaSnapshot, from: &str, to: &str) -> Vec<Vec<JoinHop>> {
    let relations = relations(snapshot);
    let mut neighbours: BTreeMap<&str, Vec<JoinHop>> = BTreeMap::new();
    for rel in &relations {
        let pairs: Vec<(String, String)> = rel
            .key
            .columns
            .iter()
            .cloned()
            .zip(rel.key.ref_columns.iter().cloned())
            .collect();
        neighbours.entry(&rel.from).or_default().push(JoinHop {
            from: rel.from.clone(),
            to: rel.to.clone(),
            key_name: rel.key.name.clone(),
            columns: pairs.clone(),
            forward: true,
        });
        if rel.from != rel.to {
            neighbours.entry(&rel.to).or_default().push(JoinHop {
                from: rel.to.clone(),
                to: rel.from.clone(),
                key_name: rel.key.name.clone(),
                columns: pairs.into_iter().map(|(a, b)| (b, a)).collect(),
                forward: false,
            });
        }
    }

    if from == to {
        return Vec::new();
    }

    // Breadth-first by distance, keeping every predecessor hop that reaches
    // a table at its shortest distance, then unwinding all of them.
    let mut distance: BTreeMap<&str, usize> = BTreeMap::from([(from, 0)]);
    let mut via: BTreeMap<&str, Vec<&JoinHop>> = BTreeMap::new();
    let mut queue = VecDeque::from([from]);
    while let Some(table) = queue.pop_front() {
        let here = distance[table];
        if distance.get(to).is_some_and(|&best| here >= best) {
            break;
        }
        for hop in neighbours.get(table).into_iter().flatten() {
            let next = hop.to.as_str();
            match distance.get(next) {
                None => {
                    distance.insert(next, here + 1);
                    via.entry(next).or_default().push(hop);
                    queue.push_back(next);
                }
                Some(&known) if known == here + 1 => via.entry(next).or_default().push(hop),
                Some(_) => {}
            }
        }
    }
    if !distance.contains_key(to) {
        return Vec::new();
    }

    let mut paths = Vec::new();
    unwind(&via, from, to, &mut Vec::new(), &mut paths);
    paths
}

fn unwind<'a>(
    via: &BTreeMap<&str, Vec<&'a JoinHop>>,
    from: &str,
    at: &str,
    tail: &mut Vec<&'a JoinHop>,
    paths: &mut Vec<Vec<JoinHop>>,
) {
    if paths.len() >= MAX_PATHS {
        return;
    }
    if at == from {
        paths.push(tail.iter().rev().map(|hop| (*hop).clone()).collect());
        return;
    }
    for hop in via.get(at).into_iter().flatten() {
        tail.push(hop);
        unwind(via, from, &hop.from, tail, paths);
        tail.pop();
    }
}

/// The path as a `FROM … JOIN … ON …` clause, aliasing each table `t0`,
/// `t1`, … so a table that appears twice still joins correctly.
pub fn join_sql(hops: &[JoinHop]) -> String {
    let Some(first) = hops.first() else {
        return String::new();
    };
    let mut sql = format!("FROM {} t0", identifier(&first.from));
    for (index, hop) in hops.iter().enumerate() {
        let conditions = hop
            .columns
            .iter()
            .map(|(a, b)| {
                format!(
                    "t{}.{} = t{}.{}",
                    index + 1,
                    quote_identifier(b),
                    index,
                    quote_identifier(a)
                )
            })
            .collect::<Vec<_>>()
            .join(" AND ");
        let _ = write!(
            sql,
            "\nJOIN {} t{} ON {conditions}",
            identifier(&hop.to),
            index + 1
        );
    }
    sql
}

/// The tables, edges and SQL of a path, as the diagram highlights it.
pub fn to_join_path(hops: &[JoinHop]) -> JoinPath {
    let mut tables: Vec<String> = hops
        .first()
        .map(|hop| hop.from.clone())
        .into_iter()
        .collect();
    tables.extend(hops.iter().map(|hop| hop.to.clone()));
    JoinPath {
        tables,
        edges: hops
            .iter()
            .map(|hop| {
                let owner = if hop.forward { &hop.from } else { &hop.to };
                (owner.clone(), hop.key_name.clone())
            })
            .collect(),
        sql: join_sql(hops),
    }
}

/// `a.x = b.y` style description of one hop, for the model.
pub fn describe_hop(hop: &JoinHop) -> String {
    let conditions = hop
        .columns
        .iter()
        .map(|(a, b)| format!("{}.{a} = {}.{b}", hop.from, hop.to))
        .collect::<Vec<_>>()
        .join(" AND ");
    format!("{} → {} ON {conditions}", hop.from, hop.to)
}

/// `schema.table` key as a SQL identifier, bare for `public`.
fn identifier(key: &str) -> String {
    match key.split_once('.') {
        Some((schema, table)) => qualified_table_identifier(schema, table),
        None => quote_identifier(key),
    }
}

#[cfg(test)]
pub mod test_support {
    use crate::db::schema::{ColumnInfo, ForeignKeyInfo, SchemaInfo, SchemaSnapshot, TableInfo};

    /// A `public` table with `columns` (the first is the primary key) and one
    /// single-column foreign key per `(column, referenced table)`.
    pub fn table(name: &str, columns: &[&str], refs: &[(&str, &str)]) -> TableInfo {
        TableInfo {
            name: name.to_string(),
            columns: columns
                .iter()
                .enumerate()
                .map(|(index, column)| ColumnInfo {
                    name: (*column).to_string(),
                    data_type: "bigint".to_string(),
                    is_primary_key: index == 0,
                })
                .collect(),
            approx_row_count: Some(10),
            foreign_keys: refs
                .iter()
                .map(|(column, target)| ForeignKeyInfo {
                    name: format!("{name}_{column}_fkey"),
                    columns: vec![(*column).to_string()],
                    ref_schema: "public".to_string(),
                    ref_table: (*target).to_string(),
                    ref_columns: vec!["id".to_string()],
                })
                .collect(),
        }
    }

    pub fn snapshot(tables: Vec<TableInfo>) -> SchemaSnapshot {
        SchemaSnapshot {
            schemas: vec![SchemaInfo {
                name: "public".to_string(),
                tables,
            }],
        }
    }

    /// The docker seed database's shape: customers, addresses, orders with a
    /// billing and a shipping address, order items, products, categories.
    pub fn shop() -> SchemaSnapshot {
        snapshot(vec![
            table("customers", &["id", "email"], &[]),
            table(
                "addresses",
                &["id", "customer_id"],
                &[("customer_id", "customers")],
            ),
            table("categories", &["id", "name"], &[]),
            table(
                "products",
                &["id", "category_id"],
                &[("category_id", "categories")],
            ),
            table(
                "orders",
                &[
                    "id",
                    "customer_id",
                    "billing_address_id",
                    "shipping_address_id",
                ],
                &[
                    ("customer_id", "customers"),
                    ("billing_address_id", "addresses"),
                    ("shipping_address_id", "addresses"),
                ],
            ),
            table(
                "order_items",
                &["id", "order_id", "product_id"],
                &[("order_id", "orders"), ("product_id", "products")],
            ),
            table("tags", &["id"], &[]),
        ])
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::test_support::{shop, snapshot, table};
    use super::*;

    fn route(hops: &[JoinHop]) -> Vec<String> {
        to_join_path(hops).tables
    }

    #[test]
    fn tables_resolve_by_bare_or_qualified_name_ignoring_case() {
        let shop = shop();
        assert_eq!(
            resolve_table_key(&shop, "Orders"),
            Ok("public.orders".into())
        );
        assert_eq!(
            resolve_table_key(&shop, "public.ORDER_ITEMS"),
            Ok("public.order_items".into())
        );
        assert!(resolve_table_key(&shop, "nope")
            .unwrap_err()
            .contains("no table"));
    }

    #[test]
    fn a_bare_name_in_two_schemas_is_ambiguous() {
        let mut snap = snapshot(vec![table("users", &["id"], &[])]);
        snap.schemas.push(SchemaInfo {
            name: "auth".to_string(),
            tables: vec![table("users", &["id"], &[])],
        });
        let error = resolve_table_key(&snap, "users").unwrap_err();
        assert!(error.contains("auth.users") && error.contains("public.users"));
        assert_eq!(
            resolve_table_key(&snap, "auth.users"),
            Ok("auth.users".into())
        );
    }

    #[test]
    fn incoming_lists_every_key_that_references_a_table() {
        let shop = shop();
        let relations = relations(&shop);
        let mut into: Vec<_> = incoming(&relations, "public.addresses")
            .into_iter()
            .map(|rel| rel.key.columns[0].clone())
            .collect();
        into.sort();
        assert_eq!(into, ["billing_address_id", "shipping_address_id"]);
    }

    #[test]
    fn a_direct_reference_is_a_one_hop_path() {
        let paths = join_paths(&shop(), "public.orders", "public.customers");
        assert_eq!(paths.len(), 1);
        assert_eq!(route(&paths[0]), ["public.orders", "public.customers"]);
        assert!(paths[0][0].forward);
        assert_eq!(
            paths[0][0].columns,
            [("customer_id".to_string(), "id".to_string())]
        );
    }

    #[test]
    fn paths_walk_keys_in_both_directions() {
        let paths = join_paths(&shop(), "public.categories", "public.orders");
        assert_eq!(paths.len(), 1);
        assert_eq!(
            route(&paths[0]),
            [
                "public.categories",
                "public.products",
                "public.order_items",
                "public.orders"
            ]
        );
        assert!(!paths[0][0].forward);
    }

    #[test]
    fn ties_come_back_as_alternatives() {
        let paths = join_paths(&shop(), "public.orders", "public.addresses");
        let keys: Vec<_> = paths.iter().map(|path| path[0].key_name.clone()).collect();
        assert_eq!(
            keys,
            [
                "orders_billing_address_id_fkey",
                "orders_shipping_address_id_fkey"
            ]
        );
    }

    #[test]
    fn unconnected_and_identical_tables_have_no_path() {
        assert!(join_paths(&shop(), "public.tags", "public.orders").is_empty());
        assert!(join_paths(&shop(), "public.orders", "public.orders").is_empty());
    }

    #[test]
    fn composite_keys_join_on_every_column_pair() {
        let mut child = table("line", &["id", "a", "b"], &[]);
        child.foreign_keys.push(ForeignKeyInfo {
            name: "line_parent_fkey".to_string(),
            columns: vec!["a".to_string(), "b".to_string()],
            ref_schema: "public".to_string(),
            ref_table: "parent".to_string(),
            ref_columns: vec!["x".to_string(), "y".to_string()],
        });
        let snap = snapshot(vec![table("parent", &["x", "y"], &[]), child]);
        let paths = join_paths(&snap, "public.parent", "public.line");
        assert_eq!(
            join_sql(&paths[0]),
            "FROM parent t0\nJOIN line t1 ON t1.a = t0.x AND t1.b = t0.y"
        );
    }

    #[test]
    fn join_sql_aliases_each_hop_and_quotes_identifiers() {
        let paths = join_paths(&shop(), "public.order_items", "public.customers");
        assert_eq!(
            join_sql(&paths[0]),
            "FROM order_items t0\n\
             JOIN orders t1 ON t1.id = t0.order_id\n\
             JOIN customers t2 ON t2.id = t1.customer_id"
        );
        let path = to_join_path(&paths[0]);
        assert_eq!(
            path.edges,
            [
                (
                    "public.order_items".to_string(),
                    "order_items_order_id_fkey".to_string()
                ),
                (
                    "public.orders".to_string(),
                    "orders_customer_id_fkey".to_string()
                ),
            ]
        );
    }

    #[test]
    fn hops_describe_their_join_condition() {
        let paths = join_paths(&shop(), "public.customers", "public.orders");
        assert_eq!(
            describe_hop(&paths[0][0]),
            "public.customers → public.orders ON public.customers.id = public.orders.customer_id"
        );
    }
}
