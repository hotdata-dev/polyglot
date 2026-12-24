//! Tests for custom dialect support.
//!
//! These tests validate the `CustomDialectBuilder` API, the global custom dialect
//! registry, and name-based dialect lookup and transpilation.

use polyglot_sql::dialects::{transform_recursive, CustomDialectBuilder, Dialect, DialectType};
use polyglot_sql::expressions::Expression;
use polyglot_sql::generator::NormalizeFunctions;
use polyglot_sql::{
    generate_by_name, parse_by_name, transpile_by_name, transpile_with_by_name,
    unregister_custom_dialect, TranspileOptions,
};

/// Helper to ensure cleanup after each test, even on panic.
struct DialectGuard(&'static str);

impl Drop for DialectGuard {
    fn drop(&mut self) {
        unregister_custom_dialect(self.0);
    }
}

#[test]
fn test_custom_dialect_lowercase_functions() {
    let _guard = DialectGuard("test_lower_funcs");

    CustomDialectBuilder::new("test_lower_funcs")
        .based_on(DialectType::PostgreSQL)
        .generator_config_modifier(|gc| {
            gc.normalize_functions = NormalizeFunctions::Lower;
        })
        .register()
        .unwrap();

    let d = Dialect::get_by_name("test_lower_funcs").unwrap();
    let exprs = d.parse("SELECT COUNT(*), MAX(id) FROM users").unwrap();
    let sql = d.generate(&exprs[0]).unwrap();

    assert!(
        sql.contains("count("),
        "Expected lowercase 'count(' in: {}",
        sql
    );
    assert!(
        sql.contains("max("),
        "Expected lowercase 'max(' in: {}",
        sql
    );
}

#[test]
fn test_custom_dialect_uppercase_keywords() {
    let _guard = DialectGuard("test_upper_kw");

    CustomDialectBuilder::new("test_upper_kw")
        .based_on(DialectType::Generic)
        .generator_config_modifier(|gc| {
            gc.uppercase_keywords = true;
        })
        .register()
        .unwrap();

    let d = Dialect::get_by_name("test_upper_kw").unwrap();
    let exprs = d.parse("select 1").unwrap();
    let sql = d.generate(&exprs[0]).unwrap();

    assert!(
        sql.starts_with("SELECT"),
        "Expected uppercase SELECT in: {}",
        sql
    );
}

#[test]
fn test_custom_dialect_transform() {
    let _guard = DialectGuard("test_transform");

    // Custom transform that renames MY_FUNC to COALESCE
    CustomDialectBuilder::new("test_transform")
        .based_on(DialectType::Generic)
        .transform_fn(|expr| {
            if let polyglot_sql::Expression::Function(ref f) = expr {
                if f.name.eq_ignore_ascii_case("MY_FUNC") {
                    let mut f = f.clone();
                    f.name = "COALESCE".to_string();
                    return Ok(polyglot_sql::Expression::Function(f));
                }
            }
            Ok(expr)
        })
        .register()
        .unwrap();

    let d = Dialect::get_by_name("test_transform").unwrap();
    let exprs = d.parse("SELECT MY_FUNC(a, b)").unwrap();
    let transformed = d.transform(exprs[0].clone()).unwrap();
    let sql = d.generate(&transformed).unwrap();

    assert!(sql.contains("COALESCE"), "Expected COALESCE in: {}", sql);
    assert!(!sql.contains("MY_FUNC"), "Expected no MY_FUNC in: {}", sql);
}

#[test]
fn test_custom_dialect_preprocess() {
    let _guard = DialectGuard("test_preprocess");

    // Custom preprocess that is a no-op (just passes through)
    CustomDialectBuilder::new("test_preprocess")
        .based_on(DialectType::PostgreSQL)
        .preprocess_fn(|expr| {
            // No-op preprocessing — overrides the base dialect's preprocessing
            Ok(expr)
        })
        .register()
        .unwrap();

    let d = Dialect::get_by_name("test_preprocess").unwrap();
    let exprs = d.parse("SELECT 1").unwrap();
    let transformed = d.transform(exprs[0].clone()).unwrap();
    let sql = d.generate(&transformed).unwrap();

    assert_eq!(sql, "SELECT 1");
}

#[test]
fn test_builtin_name_collision() {
    let result = CustomDialectBuilder::new("postgresql")
        .based_on(DialectType::Generic)
        .register();

    assert!(
        result.is_err(),
        "Should reject built-in dialect name 'postgresql'"
    );
    let err_msg = result.unwrap_err().to_string();
    assert!(
        err_msg.contains("collides with built-in"),
        "Error should mention collision: {}",
        err_msg
    );
}

#[test]
fn test_builtin_name_collision_alias() {
    // "postgres" is an alias for PostgreSQL
    let result = CustomDialectBuilder::new("postgres")
        .based_on(DialectType::Generic)
        .register();

    assert!(
        result.is_err(),
        "Should reject built-in dialect alias 'postgres'"
    );
}

#[test]
fn test_duplicate_registration() {
    let _guard = DialectGuard("test_dup");

    CustomDialectBuilder::new("test_dup").register().unwrap();

    let result = CustomDialectBuilder::new("test_dup").register();

    assert!(result.is_err(), "Should reject duplicate registration");
    let err_msg = result.unwrap_err().to_string();
    assert!(
        err_msg.contains("already registered"),
        "Error should mention duplicate: {}",
        err_msg
    );
}

#[test]
fn test_get_by_name_builtin() {
    let d = Dialect::get_by_name("postgresql");
    assert!(d.is_some(), "Should find built-in dialect 'postgresql'");
    assert_eq!(d.unwrap().dialect_type(), DialectType::PostgreSQL);

    let d2 = Dialect::get_by_name("mysql");
    assert!(d2.is_some(), "Should find built-in dialect 'mysql'");
    assert_eq!(d2.unwrap().dialect_type(), DialectType::MySQL);
}

#[test]
fn test_get_by_name_unknown() {
    let d = Dialect::get_by_name("nonexistent_dialect_xyz");
    assert!(d.is_none(), "Should return None for unknown dialect");
}

#[test]
fn test_transpile_by_name() {
    let _guard = DialectGuard("test_transpile_custom");

    CustomDialectBuilder::new("test_transpile_custom")
        .based_on(DialectType::DuckDB)
        .generator_config_modifier(|gc| {
            gc.normalize_functions = NormalizeFunctions::Lower;
        })
        .register()
        .unwrap();

    // Transpile from built-in DuckDB to custom dialect
    let result = transpile_by_name("SELECT COUNT(*)", "duckdb", "test_transpile_custom").unwrap();
    assert_eq!(result.len(), 1);
    assert!(
        result[0].contains("count("),
        "Expected lowercase count in: {}",
        result[0]
    );

    // Also test transpile_by_name with two built-in dialects
    let result2 = transpile_by_name("SELECT 1", "postgresql", "mysql").unwrap();
    assert_eq!(result2.len(), 1);
}

#[test]
fn test_transpile_by_name_unknown_dialect() {
    let result = transpile_by_name("SELECT 1", "no_such_dialect", "mysql");
    assert!(result.is_err(), "Should error on unknown source dialect");

    let result2 = transpile_by_name("SELECT 1", "mysql", "no_such_dialect");
    assert!(result2.is_err(), "Should error on unknown target dialect");
}

#[test]
fn test_unregister() {
    CustomDialectBuilder::new("test_unreg").register().unwrap();

    assert!(Dialect::get_by_name("test_unreg").is_some());

    let removed = unregister_custom_dialect("test_unreg");
    assert!(removed, "Should return true when dialect was found");

    assert!(Dialect::get_by_name("test_unreg").is_none());

    // Double unregister should return false
    let removed2 = unregister_custom_dialect("test_unreg");
    assert!(
        !removed2,
        "Should return false when dialect already removed"
    );
}

#[test]
fn test_parse_by_name() {
    let exprs = parse_by_name("SELECT 1; SELECT 2", "postgresql").unwrap();
    assert_eq!(exprs.len(), 2);

    let err = parse_by_name("SELECT 1", "no_such_dialect");
    assert!(err.is_err());
}

#[test]
fn test_generate_by_name() {
    let exprs = parse_by_name("SELECT 1", "generic").unwrap();
    let sql = generate_by_name(&exprs[0], "generic").unwrap();
    assert_eq!(sql, "SELECT 1");

    let err = generate_by_name(&exprs[0], "no_such_dialect");
    assert!(err.is_err());
}

#[test]
fn test_custom_dialect_inherits_base_parsing() {
    let _guard = DialectGuard("test_inherit_parse");

    // Based on BigQuery (which supports backtick identifiers)
    CustomDialectBuilder::new("test_inherit_parse")
        .based_on(DialectType::BigQuery)
        .register()
        .unwrap();

    let d = Dialect::get_by_name("test_inherit_parse").unwrap();
    // BigQuery uses backtick identifiers — parsing should work
    let exprs = d.parse("SELECT `my_column` FROM `my_table`").unwrap();
    assert_eq!(exprs.len(), 1);
}

/// Registers a dialect whose transform rejects `FAIL_ME(...)` and an ORDER BY
/// item on `fail_wrapper`, and runs a default-options transpile on `NESTED()`.
fn register_rejecting_dialect(name: &str) {
    let this_dialect = name.to_string();
    CustomDialectBuilder::new(name)
        .based_on(DialectType::PostgreSQL)
        .transform_fn(move |expr| {
            let reject = |what: &str| {
                Err(polyglot_sql::Error::unsupported(
                    what,
                    "test_propagate_errors",
                ))
            };
            match &expr {
                Expression::Function(f) if f.name.eq_ignore_ascii_case("FAIL_ME") => {
                    reject("FAIL_ME")
                }
                Expression::Function(f) if f.name.eq_ignore_ascii_case("NESTED") => {
                    transpile_by_name("SELECT 1", "generic", "generic")?;
                    Ok(expr)
                }
                Expression::Function(f) if f.name.eq_ignore_ascii_case("NESTED_ENABLED") => {
                    let mut opts = TranspileOptions::default();
                    opts.propagate_transform_errors = true;
                    let sql = "SELECT x FROM t ORDER BY FAIL_ME(x)";
                    assert!(transpile_with_by_name(sql, "postgresql", &this_dialect, &opts).is_err());
                    Ok(expr)
                }
                Expression::Function(f) if f.name.eq_ignore_ascii_case("PANIC_ME") => {
                    panic!("PANIC_ME")
                }
                Expression::Ordered(o)
                    if matches!(&o.this, Expression::Column(c) if c.name.name == "fail_wrapper") =>
                {
                    reject("ordered wrapper")
                }
                _ => Ok(expr),
            }
        })
        .register()
        .unwrap();
}

const REJECTED_IN_FALLBACK_SITES: &[&str] = &[
    "WITH c AS (SELECT FAIL_ME(x) FROM t) SELECT * FROM c",
    "SELECT x FROM t ORDER BY FAIL_ME(x)",
    "SELECT x FROM t ORDER BY fail_wrapper",
    "SELECT x FROM a UNION SELECT x FROM b ORDER BY FAIL_ME(x)",
    "SELECT x FROM a INTERSECT SELECT x FROM b ORDER BY FAIL_ME(x)",
    "SELECT x FROM a EXCEPT SELECT x FROM b ORDER BY FAIL_ME(x)",
    "SELECT SUM(x) OVER w FROM t WINDOW w AS (ORDER BY FAIL_ME(x))",
    "SELECT STRING_AGG(x, ',' ORDER BY FAIL_ME(x)) FROM t",
    "SELECT PERCENTILE_CONT(0.5) WITHIN GROUP (ORDER BY FAIL_ME(x)) FROM t",
    "SELECT CASE WHEN FAIL_ME(x) THEN 1 END FROM t",
    "SELECT CASE WHEN x THEN FAIL_ME(x) END FROM t",
    "UPDATE t SET x = FAIL_ME(y)",
    "DELETE FROM t ORDER BY FAIL_ME(x)",
];

#[test]
fn test_custom_dialect_transform_errors_fall_back_by_default() {
    let _guard = DialectGuard("test_errors_default");
    register_rejecting_dialect("test_errors_default");

    for sql in REJECTED_IN_FALLBACK_SITES {
        let out = transpile_by_name(sql, "postgresql", "test_errors_default")
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
        assert_eq!(out[0], *sql);
    }
}

#[test]
fn test_custom_dialect_transform_errors_propagate_when_enabled() {
    let _guard = DialectGuard("test_errors_propagate");
    register_rejecting_dialect("test_errors_propagate");
    let mut opts = TranspileOptions::default();
    opts.propagate_transform_errors = true;

    for sql in REJECTED_IN_FALLBACK_SITES {
        let err = transpile_with_by_name(sql, "postgresql", "test_errors_propagate", &opts)
            .expect_err(sql)
            .to_string();
        assert!(
            err.contains("FAIL_ME") || err.contains("ordered wrapper"),
            "{sql}: {err}"
        );
    }

    // A nested default-options transpile inside the transform does not turn
    // propagation off for the outer one.
    let sql = "SELECT NESTED() FROM t ORDER BY FAIL_ME(x)";
    assert!(transpile_with_by_name(sql, "postgresql", "test_errors_propagate", &opts).is_err());

    // The setting ends with each transpile. A direct transform_recursive
    // call outside any transpile must keep the rejected subtree.
    let direct_call_falls_back = || {
        let expr = parse_by_name("SELECT x FROM t ORDER BY FAIL_ME(x)", "postgresql")
            .unwrap()
            .remove(0);
        transform_recursive(expr, &|node| match &node {
            Expression::Function(f) if f.name.eq_ignore_ascii_case("FAIL_ME") => Err(
                polyglot_sql::Error::unsupported("FAIL_ME", "test_propagate_errors"),
            ),
            _ => Ok(node),
        })
        .is_ok()
    };
    let run = |sql: &str, opts: &TranspileOptions| {
        transpile_with_by_name(sql, "postgresql", "test_errors_propagate", opts)
    };
    assert!(direct_call_falls_back());

    // (a) After an enabled transpile that returned an error.
    assert!(run(REJECTED_IN_FALLBACK_SITES[0], &opts).is_err());
    assert!(direct_call_falls_back(), "after an error");

    // (b) After an enabled transpile that succeeded.
    assert!(run("SELECT x FROM t", &opts).is_ok());
    assert!(direct_call_falls_back(), "after a success");

    // (c) After an enabled transpile whose transform panicked.
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run("SELECT PANIC_ME() FROM t", &opts)
    }));
    assert!(panicked.is_err());
    assert!(direct_call_falls_back(), "after a panic");

    // (d) An enabled transpile nested in a disabled one: the inner one errors
    // (asserted in the transform), the outer one still keeps the subtree.
    let sql = "SELECT NESTED_ENABLED() FROM t ORDER BY FAIL_ME(x)";
    let out = run(sql, &TranspileOptions::default()).unwrap();
    assert_eq!(out[0], sql);
    assert!(direct_call_falls_back(), "after a nested transpile");
}
