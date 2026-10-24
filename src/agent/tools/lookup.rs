//! Turning the table names the model writes into table keys, with errors
//! worded so the model can correct itself.

use crate::db::schema::{resolve_tables, table_key, SchemaSnapshot};

/// The error for a name no table has.
pub fn no_such_table(wanted: &str) -> String {
    format!("There's no table named `{wanted}`. Run read_schema to see what's available.")
}

/// The key of the one table named `wanted`, or a message the model can act
/// on when there is none or the name is ambiguous.
pub fn resolve_table_key(snapshot: &SchemaSnapshot, wanted: &str) -> Result<String, String> {
    match resolve_tables(snapshot, wanted).as_slice() {
        [] => Err(no_such_table(wanted)),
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::db::schema::test_support::{shop, snapshot, table};
    use crate::db::schema::SchemaInfo;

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
        assert_eq!(resolve_table_key(&shop, "nope"), Err(no_such_table("nope")));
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
}
