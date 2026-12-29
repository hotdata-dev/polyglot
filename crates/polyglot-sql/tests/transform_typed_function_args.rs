//! `transform_recursive` walks the arguments of typed function nodes, so a
//! dialect transform sees the inner call already rewritten for the target.
use std::cell::RefCell;

use polyglot_sql::dialects::transform_recursive;
use polyglot_sql::{parse, transpile, DialectType};

fn t(sql: &str, from: DialectType, to: DialectType) -> String {
    transpile(sql, from, to).unwrap().join("; ")
}

#[test]
fn transform_recursive_visits_typed_function_arguments() {
    for (sql, node) in [
        ("SELECT YEAR(c)", "year"),
        ("SELECT ARRAY_SIZE(c)", "array_size"),
        ("SELECT LAST_DAY(c)", "last_day"),
        ("SELECT CARDINALITY(c)", "cardinality"),
        ("SELECT ARRAY_APPEND(c, 1)", "array_append"),
        ("SELECT NVL2(c, 1, 0)", "nvl2"),
    ] {
        let expr = parse(sql, DialectType::Generic).unwrap().remove(0);
        let order = RefCell::new(Vec::new());
        transform_recursive(expr, &|e| {
            order.borrow_mut().push(e.variant_name().to_string());
            Ok(e)
        })
        .unwrap();
        let order = order.into_inner();
        let column = order.iter().position(|n| n == "column");
        let parent = order.iter().position(|n| n == node);
        assert!(
            matches!((column, parent), (Some(c), Some(p)) if c < p),
            "{sql}: {order:?}"
        );
    }
}

#[test]
fn typed_function_arguments_are_rewritten_for_the_target() {
    for (sql, from, to, want) in [
        (
            "SELECT CARDINALITY(ARRAY_CONSTRUCT(1, 2)) AS v",
            DialectType::Snowflake,
            DialectType::DataFusion,
            "SELECT CARDINALITY([1, 2]) AS v",
        ),
        (
            "SELECT ARRAY_APPEND(ARRAY_CONSTRUCT(1, 2), 3) AS v",
            DialectType::Snowflake,
            DialectType::DuckDB,
            "SELECT LIST_APPEND([1, 2], 3) AS v",
        ),
        (
            "SELECT year(if(c, d1, d2)) AS v FROM t",
            DialectType::DuckDB,
            DialectType::Snowflake,
            "SELECT YEAR(CASE WHEN c THEN d1 ELSE d2 END) AS v FROM t",
        ),
        (
            "SELECT NVL2(ARRAY_CONSTRUCT(1), 1, 0) AS v",
            DialectType::Snowflake,
            DialectType::DataFusion,
            "SELECT CASE WHEN NOT [1] IS NULL THEN 1 ELSE 0 END AS v",
        ),
    ] {
        assert_eq!(t(sql, from, to), want, "{sql}");
    }
}
