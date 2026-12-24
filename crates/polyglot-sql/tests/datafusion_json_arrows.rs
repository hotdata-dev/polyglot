//! Opt-in JSON `->` / `->>` operators for the DataFusion target.
use polyglot_sql::{Dialect, DialectType, TranspileOptions};

fn run(src: DialectType, sql: &str, on: bool) -> String {
    let mut opts = TranspileOptions::default();
    opts.datafusion_json_arrows = on;
    Dialect::get(src)
        .transpile_with(sql, DialectType::DataFusion, opts)
        .unwrap()
        .remove(0)
}

#[test]
fn json_arrows_become_functions_by_default() {
    assert_eq!(
        run(
            DialectType::PostgreSQL,
            "SELECT col -> 'a' ->> 'b' FROM t",
            false
        ),
        "SELECT JSON_EXTRACT_SCALAR(JSON_EXTRACT(col, 'a'), 'b') FROM t"
    );
}

#[test]
fn json_arrows_are_kept_when_enabled() {
    let pg = DialectType::PostgreSQL;
    assert_eq!(
        run(pg, "SELECT col -> 'a' FROM t", true),
        "SELECT col -> 'a' FROM t"
    );
    assert_eq!(
        run(pg, "SELECT col ->> 'a' FROM t", true),
        "SELECT col ->> 'a' FROM t"
    );
    assert_eq!(
        run(pg, "SELECT col -> 'a' ->> 'b' FROM t", true),
        "SELECT col -> 'a' ->> 'b' FROM t"
    );
}

#[test]
fn json_arrows_are_parenthesized_as_operands() {
    let pg = DialectType::PostgreSQL;
    for (sql, want) in [
        (
            "SELECT (col -> 0) + 1 FROM t",
            "SELECT (col -> 0) + 1 FROM t",
        ),
        (
            "SELECT 1 + (col -> 0) FROM t",
            "SELECT 1 + (col -> 0) FROM t",
        ),
        (
            "SELECT (col ->> 'a') = 'x' FROM t",
            "SELECT (col ->> 'a') = 'x' FROM t",
        ),
        (
            "SELECT * FROM t WHERE (a -> 'k') IS NOT NULL AND (b ->> 'k') = 'x'",
            "SELECT * FROM t WHERE (a -> 'k') IS NOT NULL AND (b ->> 'k') = 'x'",
        ),
        (
            "SELECT (a ->> 'k') || 'z' FROM t",
            "SELECT (a ->> 'k') || 'z' FROM t",
        ),
        // Parentheses added where the source grouping was implicit.
        (
            "SELECT col ->> 'a' = 'x' FROM t",
            "SELECT (col ->> 'a') = 'x' FROM t",
        ),
        (
            "SELECT 'x' = col ->> 'a' FROM t",
            "SELECT 'x' = (col ->> 'a') FROM t",
        ),
        // No parentheses for chains, function arguments or select items.
        ("SELECT f(col -> 'a') FROM t", "SELECT f(col -> 'a') FROM t"),
        (
            "SELECT col -> 'a' -> 'b' FROM t",
            "SELECT col -> 'a' -> 'b' FROM t",
        ),
    ] {
        assert_eq!(run(pg, sql, true), want);
    }
}

#[test]
fn custom_dialect_config_enables_arrows_with_default_options() {
    polyglot_sql::CustomDialectBuilder::new("df_json_arrows")
        .based_on(DialectType::DataFusion)
        .generator_config_modifier(|c| c.datafusion_json_arrows = true)
        .register()
        .unwrap();
    let target = Dialect::get_by_name("df_json_arrows").unwrap();
    let out = Dialect::get(DialectType::PostgreSQL)
        .transpile("SELECT col -> 'a' FROM t", &target)
        .unwrap();
    polyglot_sql::unregister_custom_dialect("df_json_arrows");
    assert_eq!(out, vec!["SELECT col -> 'a' FROM t"]);
}

#[test]
fn option_does_not_affect_other_targets() {
    let mut opts = TranspileOptions::default();
    opts.datafusion_json_arrows = true;
    let out = Dialect::get(DialectType::PostgreSQL)
        .transpile_with("SELECT col -> 'a' FROM t", DialectType::Snowflake, opts)
        .unwrap();
    assert!(!out[0].contains("->"), "{}", out[0]);
}
