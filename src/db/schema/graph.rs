//! The foreign-key graph over a schema snapshot: the relations into and
//! out of a table, and shortest join paths between two tables. Pure
//! functions, so the agent tools and the diagram share them.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;

use super::{table_key, ForeignKeyInfo, SchemaSnapshot};
use crate::sql::ident::{qualified_table_identifier, quote_identifier};

/// Shortest paths beyond this many are left out of `join_paths`.
const MAX_PATHS: usize = 5;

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
    snapshot
        .tables()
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
    if from == to {
        return Vec::new();
    }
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
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::test_support::{shop, snapshot, table};
    use super::*;

    fn route(hops: &[JoinHop]) -> Vec<String> {
        to_join_path(hops).tables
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

    #[test]
    fn keys_are_quoted_as_identifiers_and_public_is_left_bare() {
        assert_eq!(identifier("public.orders"), "orders");
        assert_eq!(identifier("Sales.Order Items"), "\"Sales\".\"Order Items\"");
        assert_eq!(identifier("orders"), "orders");
    }

    #[test]
    fn column_lists_are_parenthesised() {
        assert_eq!(column_list(&["a".into()]), "(a)");
        assert_eq!(column_list(&["a".into(), "b".into()]), "(a, b)");
    }

    #[test]
    fn an_empty_path_has_no_sql() {
        assert_eq!(join_sql(&[]), "");
        assert_eq!(to_join_path(&[]).tables, Vec::<String>::new());
    }
}
