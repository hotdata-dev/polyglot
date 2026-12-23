//! `LENGTH` counts bytes in ClickHouse and the MySQL family, and characters
//! elsewhere. A CHAR_LENGTH / CHARACTER_LENGTH call over a visibly text value
//! must keep counting characters on those targets. Every other length call
//! keeps its previous output (LENGTH), because its argument may be binary, an
//! array, or a function that does not translate character for character.
use polyglot_sql::{transpile, DialectType};

fn one(sql: &str, read: DialectType, write: DialectType) -> String {
    let out = transpile(sql, read, write).unwrap();
    assert_eq!(out.len(), 1);
    out.into_iter().next().unwrap()
}

fn keeps_char_length(sql: &str, read: DialectType, write: DialectType) {
    let out = one(sql, read, write);
    assert!(out.starts_with("SELECT CHAR"), "{read:?}: {sql} -> {out}");
}

fn keeps_length(sql: &str, read: DialectType, write: DialectType) {
    let out = one(sql, read, write);
    assert!(
        out.starts_with("SELECT LENGTH(") && !out.contains("_LENGTH"),
        "{read:?}: {sql} -> {out}"
    );
}

#[test]
fn clickhouse_char_length_round_trips() {
    for (sql, expected) in [
        (
            "SELECT CHAR_LENGTH('é') AS v",
            "SELECT CHAR_LENGTH('é') AS v",
        ),
        (
            "SELECT char_length('é') AS v",
            "SELECT CHAR_LENGTH('é') AS v",
        ),
        (
            "SELECT CHARACTER_LENGTH('é') AS v",
            "SELECT CHARACTER_LENGTH('é') AS v",
        ),
        (
            "SELECT CHAR_LENGTH(s) FROM t",
            "SELECT CHAR_LENGTH(s) FROM t",
        ),
    ] {
        assert_eq!(
            one(sql, DialectType::ClickHouse, DialectType::ClickHouse),
            expected,
            "{sql}"
        );
    }
}

#[test]
fn clickhouse_length_round_trips_as_length() {
    // ClickHouse LENGTH counts bytes of a string and elements of an array.
    assert_eq!(
        one(
            "SELECT length(s), length([1, 2]), len([1, 2]) FROM t",
            DialectType::ClickHouse,
            DialectType::ClickHouse,
        ),
        "SELECT LENGTH(s), LENGTH([1, 2]), LENGTH([1, 2]) FROM t"
    );
}

#[test]
fn mysql_length_and_char_length_round_trip() {
    assert_eq!(
        one(
            "SELECT LENGTH(s), CHAR_LENGTH(s), CHARACTER_LENGTH(s) FROM t",
            DialectType::MySQL,
            DialectType::MySQL,
        ),
        "SELECT LENGTH(s), CHAR_LENGTH(s), CHARACTER_LENGTH(s) FROM t"
    );
}

#[test]
fn clickhouse_char_length_to_other_targets() {
    for (target, expected) in [
        (DialectType::DuckDB, "SELECT LENGTH('é') AS v"),
        (DialectType::PostgreSQL, "SELECT LENGTH('é') AS v"),
        (DialectType::DataFusion, "SELECT LENGTH('é') AS v"),
        (DialectType::Snowflake, "SELECT LENGTH('é') AS v"),
        (DialectType::TSQL, "SELECT LEN('é') AS v"),
        (DialectType::MySQL, "SELECT CHAR_LENGTH('é') AS v"),
    ] {
        assert_eq!(
            one(
                "SELECT CHAR_LENGTH('é') AS v",
                DialectType::ClickHouse,
                target
            ),
            expected,
            "target {target:?}"
        );
    }
}

#[test]
fn char_length_to_byte_length_targets_keeps_char_length() {
    for source in [
        DialectType::PostgreSQL,
        DialectType::BigQuery,
        DialectType::DataFusion,
    ] {
        for target in [
            DialectType::ClickHouse,
            DialectType::MySQL,
            DialectType::Doris,
            DialectType::StarRocks,
        ] {
            assert_eq!(
                one("SELECT CHAR_LENGTH(s) FROM t", source, target),
                "SELECT CHAR_LENGTH(s) FROM t",
                "{source:?} -> {target:?}"
            );
        }
    }
}

#[test]
fn length_to_byte_length_targets_is_unchanged() {
    // Without types the argument may be an array or a binary value, where
    // LENGTH counts elements or bytes. Keep LENGTH.
    for (source, sql, expected) in [
        (
            DialectType::DuckDB,
            "SELECT length(x) FROM (SELECT [1,2,3] AS x)",
            "SELECT LENGTH(x) FROM (SELECT [1, 2, 3] AS x)",
        ),
        (
            DialectType::DuckDB,
            "SELECT len(x) FROM (SELECT [1,2,3] AS x)",
            "SELECT LENGTH(x) FROM (SELECT [1, 2, 3] AS x)",
        ),
        (
            DialectType::PostgreSQL,
            "SELECT length(CAST('é' AS BYTEA))",
            "SELECT LENGTH(CAST('é' AS Nullable(String)))",
        ),
        (
            DialectType::PostgreSQL,
            "SELECT LENGTH(s) FROM t",
            "SELECT LENGTH(s) FROM t",
        ),
    ] {
        assert_eq!(
            one(sql, source, DialectType::ClickHouse),
            expected,
            "{source:?}: {sql}"
        );
    }
}

#[test]
fn polymorphic_char_length_to_byte_length_targets_is_unchanged() {
    // DuckDB and Snowflake CHAR_LENGTH are aliases of LENGTH, which also
    // counts list elements (DuckDB) or binary bytes (Snowflake). Keep LENGTH.
    for (source, sql) in [
        (
            DialectType::DuckDB,
            "SELECT char_length(x) FROM (SELECT [1,2,3] AS x)",
        ),
        (DialectType::DuckDB, "SELECT char_length([1, 2, 3]) AS v"),
        (DialectType::DuckDB, "SELECT char_length(([1, 2, 3])) AS v"),
        (DialectType::Snowflake, "SELECT CHAR_LENGTH(s) FROM t"),
    ] {
        keeps_length(sql, source, DialectType::ClickHouse);
    }
}

#[test]
fn char_length_of_visibly_text_values_keeps_char_length() {
    // Each allowlisted form, over multibyte text. Their ClickHouse and MySQL
    // translations count characters as the source does.
    for arg in [
        "'é'",
        "s",
        "(('é'))",
        "NULL",
        "CONCAT('é', s)",
        "TRIM('  é ')",
        "LTRIM('  é')",
        "RTRIM('é  ')",
        "REPLACE('éaé', 'a', 'ü')",
        "CONCAT(TRIM(CONCAT(s, 'é')), 'x')",
    ] {
        keeps_char_length(
            &format!("SELECT CHAR_LENGTH({arg}) FROM t"),
            DialectType::MySQL,
            DialectType::ClickHouse,
        );
    }
    keeps_char_length(
        "SELECT CHAR_LENGTH('é' || s) FROM t",
        DialectType::PostgreSQL,
        DialectType::ClickHouse,
    );
}

#[test]
fn char_length_of_other_values_keeps_length() {
    // Binary values, unknown or byte-translated functions, aggregates and
    // windows keep the previous output (LENGTH). Includes the review repros.
    let b = "UNHEX('C3A9')";
    for arg in [
        b.to_string(),
        format!("({b})"),
        "X'C3A9'".to_string(),
        "0xC3A9".to_string(),
        "b'1010'".to_string(),
        "_binary 'é'".to_string(),
        "BINARY 'é'".to_string(),
        "CAST('é' AS BINARY)".to_string(),
        // Casts: engines format non-text values and truncate bounded types
        // differently.
        "CAST('éa' AS CHAR(1))".to_string(),
        "CAST('é' AS CHAR)".to_string(),
        "CAST(s AS CHAR)".to_string(),
        "CAST(UNHEX('C3A9') AS CHAR)".to_string(),
        "CAST(1.0 AS CHAR)".to_string(),
        "CONCAT(CAST(TRUE AS CHAR), 'ééé')".to_string(),
        "CONVERT('é' USING binary)".to_string(),
        "CHAR(195, 169)".to_string(),
        "'é' COLLATE utf8mb4_bin".to_string(),
        format!("CONCAT({b}, 'é')"),
        format!("CONCAT({b}, 'é' COLLATE utf8mb4_bin)"),
        format!("COALESCE('é', {b})"),
        // NULL handling inside CONCAT differs, so COALESCE can pick another value.
        "COALESCE(CONCAT('ab', NULL), 'é')".to_string(),
        "IFNULL(s, 'é')".to_string(),
        // CONCAT_WS skips NULL arguments, so NULL handling inside CONCAT matters.
        "CONCAT_WS('', CONCAT('ab', NULL), 'éé')".to_string(),
        "CONCAT_WS('é', 'ü', s)".to_string(),
        format!("CASE WHEN 1 = 1 THEN {b} ELSE 'a' END"),
        format!("IF(1 = 1, 'a', {b})"),
        // The predicate can pick a different branch on each engine.
        "CASE WHEN 'a' = 'A' THEN 'ab' ELSE 'é' END".to_string(),
        "IF('a' = 'A', 'ab', 'é')".to_string(),
        "CASE WHEN s = 'a' THEN 'é' ELSE s END".to_string(),
        format!("UPPER({b})"),
        "UPPER('ß')".to_string(),
        "UPPER('ﬃ')".to_string(),
        "UPPER('ǰ')".to_string(),
        "LOWER('İ')".to_string(),
        "UCASE('ß')".to_string(),
        "LCASE('İ')".to_string(),
        format!("REPLACE('é', {b}, 'b')"),
        "TRIM('é' FROM 'éaé')".to_string(),
        "SUBSTRING('éüa', 2, 2)".to_string(),
        "LEFT('éüa', 2)".to_string(),
        "RIGHT('éüa', 2)".to_string(),
        "LPAD('é', 4, 'x')".to_string(),
        "RPAD('é', 4, 'x')".to_string(),
        "REVERSE('éü')".to_string(),
        format!("SUBSTRING_INDEX({b}, 'x', 1)"),
        format!("ELT(UNHEX('31'), 'é', 'a')"),
        format!("GREATEST('a', {b})"),
        format!("MAX({b})"),
        format!("MIN({b}) OVER ()"),
        format!("FIRST_VALUE({b}) OVER ()"),
        "MD5('é')".to_string(),
        "(SELECT 'é')".to_string(),
        format!("{}'é'{}", "(".repeat(40), ")".repeat(40)),
    ] {
        keeps_length(
            &format!("SELECT CHAR_LENGTH({arg})"),
            DialectType::MySQL,
            DialectType::ClickHouse,
        );
    }
    for (source, sql) in [
        (DialectType::ClickHouse, "SELECT CHAR_LENGTH(unhex('C3A9'))"),
        (DialectType::DataFusion, "SELECT CHAR_LENGTH(X'C3A9')"),
        (DialectType::DataFusion, "SELECT CHAR_LENGTH(UPPER('ß'))"),
        (DialectType::DataFusion, "SELECT CHAR_LENGTH(UPPER('ﬃ'))"),
        (DialectType::DataFusion, "SELECT CHAR_LENGTH(UPPER('ǰ'))"),
        (DialectType::ClickHouse, "SELECT CHAR_LENGTH(LOWER('İ'))"),
        (
            DialectType::DataFusion,
            "SELECT CHAR_LENGTH(CASE WHEN 'a' = 'A' THEN 'é' ELSE 'ab' END)",
        ),
        (
            DialectType::DataFusion,
            "SELECT CHAR_LENGTH(CONCAT(CAST(TRUE AS CHAR), 'ééé'))",
        ),
        (
            DialectType::DataFusion,
            "SELECT CHAR_LENGTH(CAST(1.0 AS VARCHAR))",
        ),
        (
            DialectType::PostgreSQL,
            "SELECT CHAR_LENGTH(CAST(n AS VARCHAR)) FROM t",
        ),
        (
            DialectType::DataFusion,
            "SELECT CHAR_LENGTH(CAST('éa' AS CHAR(1)))",
        ),
        (
            DialectType::DataFusion,
            "SELECT CHAR_LENGTH(COALESCE(CONCAT('ab', NULL), 'é'))",
        ),
        (
            DialectType::PostgreSQL,
            "SELECT CHAR_LENGTH(COALESCE(CONCAT('ab', NULL), 'é'))",
        ),
        (
            DialectType::DataFusion,
            "SELECT CHAR_LENGTH(CONCAT_WS('', CONCAT('ab', NULL), 'éé'))",
        ),
        (DialectType::PostgreSQL, "SELECT CHAR_LENGTH('é'::VARCHAR)"),
        (
            DialectType::Redshift,
            "SELECT CHAR_LENGTH(CAST('é' AS VARBYTE))",
        ),
        (
            DialectType::BigQuery,
            "SELECT CHAR_LENGTH(FROM_HEX('c3a9'))",
        ),
        (DialectType::BigQuery, "SELECT CHAR_LENGTH(b'abc')"),
        (DialectType::PostgreSQL, "SELECT CHAR_LENGTH('é'::bytea)"),
        (
            DialectType::PostgreSQL,
            "SELECT CHAR_LENGTH('\\xc3a9'::bytea || '\\xc3a9'::bytea)",
        ),
    ] {
        keeps_length(sql, source, DialectType::ClickHouse);
    }
}

#[test]
fn char_length_of_binary_column_is_not_detected() {
    // Known limit: column types are not tracked, so a binary column is
    // taken as text.
    assert_eq!(
        one(
            "SELECT CHAR_LENGTH(b) FROM t",
            DialectType::MySQL,
            DialectType::ClickHouse,
        ),
        "SELECT CHAR_LENGTH(b) FROM t"
    );
}
