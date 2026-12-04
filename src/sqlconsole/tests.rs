use super::*;

#[test]
fn split_respects_strings_and_comments() {
    let s = split_statements("SELECT 'a;b' -- x;y\n FROM t; /* ; */ DELETE FROM \"x;y\";;  ");
    assert_eq!(s, vec!["SELECT 'a;b' \n FROM t", "DELETE FROM \"x;y\""]);
    assert!(split_statements(" ; -- только комментарий").is_empty());
}

#[test]
fn classify_kinds() {
    assert_eq!(classify("select * from t"), Kind::Read);
    assert_eq!(classify("PRAGMA table_info(t)"), Kind::Read);
    assert_eq!(classify("PRAGMA user_version = 3"), Kind::Schema);
    assert_eq!(classify("WITH x AS (SELECT 1) SELECT * FROM x"), Kind::Read);
    assert_eq!(classify("WITH x AS (SELECT 1) DELETE FROM t WHERE id IN x"), Kind::Change);
    assert_eq!(classify("SELECT 'delete' FROM t"), Kind::Read, "слово в строке не считается");
    assert_eq!(classify("update t set a = 1"), Kind::Change);
    assert_eq!(classify("CREATE TABLE z (a)"), Kind::Schema);
    assert!(matches!(classify("BEGIN"), Kind::Forbidden(_)));
    assert!(matches!(classify("vacuum"), Kind::Forbidden(_)));
}

#[cfg(feature = "sqlite")]
mod db {
    use super::super::*;
    use tvision::sqlite::{Connection, SqlValue};

    fn base() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE goods (id INTEGER PRIMARY KEY, name TEXT, qty INTEGER); INSERT INTO goods (name, qty) VALUES ('Чайник', 3), ('Утюг', 0);",
        )
        .unwrap();
        c
    }

    fn count(c: &Connection) -> i64 {
        c.query("SELECT COUNT(*) FROM goods", &[]).unwrap()[0][0].as_i64().unwrap()
    }

    #[test]
    fn read_returns_rows_with_limit() {
        let c = base();
        let Outcome::Rows { rows, truncated } = execute(&c, "SELECT name, qty FROM goods ORDER BY name;").unwrap() else { panic!() };
        assert_eq!(rows.columns, vec!["name", "qty"]);
        assert_eq!(rows.rows[0], vec![SqlValue::Text("Утюг".into()), SqlValue::Int(0)]);
        assert!(!truncated);
        let Outcome::Rows { rows, truncated } =
            execute(&c, "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 5000) SELECT i FROM n").unwrap()
        else {
            panic!()
        };
        assert_eq!((rows.rows.len(), truncated), (MAX_ROWS, true));
        let Outcome::Rows { rows, .. } = execute(&c, "PRAGMA table_info(goods)").unwrap() else { panic!() };
        assert_eq!(rows.rows.len(), 3);
    }

    #[test]
    fn errors_are_readable() {
        let c = base();
        assert!(execute(&c, "SELECT * FROM nope").unwrap_err().contains("nope"));
        assert!(execute(&c, "  ").is_err());
        assert!(execute(&c, "SELECT 1; SELECT 2").unwrap_err().contains("по одному"));
        assert!(execute(&c, "SELECT 1; DELETE FROM goods").unwrap_err().contains("Не смешивайте"));
        assert!(execute(&c, "COMMIT").unwrap_err().starts_with("COMMIT:"));
        assert_eq!(count(&c), 2);
    }

    #[test]
    fn changes_wait_for_apply_or_cancel() {
        let c = base();
        let Outcome::Pending { changed, schema, statements } =
            execute(&c, "UPDATE goods SET qty = qty + 1; DELETE FROM goods WHERE name = 'Утюг'").unwrap()
        else {
            panic!()
        };
        assert_eq!((changed, schema, statements), (3, false, 2));
        assert_eq!(count(&c), 1, "внутри транзакции изменения видны");
        finish(&c, false).unwrap();
        assert_eq!(count(&c), 2, "«Отменить» вернул всё");
        let Outcome::Pending { schema, .. } = execute(&c, "CREATE TABLE readers (name TEXT); INSERT INTO readers VALUES ('Аня')").unwrap() else {
            panic!()
        };
        assert!(schema);
        finish(&c, true).unwrap();
        let names: Vec<String> = schema_of(&c);
        assert_eq!(names, vec!["goods: id INTEGER, name TEXT, qty INTEGER", "readers: name TEXT"]);
        // Ошибка во второй команде откатывает и первую.
        let e = execute(&c, "DELETE FROM goods; INSERT INTO nope VALUES (1)").unwrap_err();
        assert!(e.contains("nope") && e.contains("INSERT INTO nope"), "{e}");
        assert_eq!(count(&c), 2);
    }

    fn schema_of(c: &Connection) -> Vec<String> {
        schema(c).unwrap().into_iter().map(|t| format!("{}: {}", t.name, t.columns.join(", "))).collect()
    }
}
