//! ClickHouse `char_length` / `character_length` count characters, `length` counts bytes.
//! The parser records the character-count spelling in `UnaryFunc::original_name`.

use polyglot_sql::expressions::Expression;
use polyglot_sql::{parse, transpile, DialectType};

fn length_name(sql: &str, dialect: DialectType) -> Option<Option<String>> {
    let stmts = parse(sql, dialect).unwrap_or_else(|e| panic!("failed to parse {sql:?}: {e}"));
    let Expression::Select(select) = &stmts[0] else {
        panic!("not a select")
    };
    match &select.expressions[0] {
        Expression::Length(f) => Some(f.original_name.clone()),
        Expression::Alias(a) => match &a.this {
            Expression::Length(f) => Some(f.original_name.clone()),
            _ => None,
        },
        _ => None,
    }
}

#[test]
fn clickhouse_records_the_character_count_spelling() {
    for (sql, want) in [
        ("SELECT char_length(s)", Some("CHAR_LENGTH")),
        ("SELECT CHAR_LENGTH(s)", Some("CHAR_LENGTH")),
        ("SELECT character_length(s)", Some("CHARACTER_LENGTH")),
        ("SELECT CHARACTER_LENGTH(s)", Some("CHARACTER_LENGTH")),
        ("SELECT length(s)", None),
        ("SELECT LENGTH(s)", None),
    ] {
        assert_eq!(
            length_name(sql, DialectType::ClickHouse),
            Some(want.map(String::from)),
            "{sql}"
        );
    }
}

#[test]
fn other_dialects_record_nothing() {
    for d in [
        DialectType::Generic,
        DialectType::MySQL,
        DialectType::PostgreSQL,
    ] {
        assert_eq!(length_name("SELECT char_length(s)", d), Some(None), "{d:?}");
    }
}

#[test]
fn generator_output_is_unchanged() {
    for target in [
        DialectType::ClickHouse,
        DialectType::PostgreSQL,
        DialectType::Generic,
    ] {
        let out = transpile(
            "SELECT char_length(s), length(s)",
            DialectType::ClickHouse,
            target,
        )
        .unwrap();
        assert_eq!(
            out[0],
            transpile(
                "SELECT length(s), length(s)",
                DialectType::ClickHouse,
                target
            )
            .unwrap()[0],
            "{target:?}"
        );
    }
}
