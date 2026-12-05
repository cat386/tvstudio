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
    use tvision::sql::SqlValue;

    fn base() -> Database {
        let db = Database::open("sqlite::memory:").unwrap();
        db.exec("CREATE TABLE goods (id INTEGER PRIMARY KEY, name TEXT, qty INTEGER)", &[]).unwrap();
        db.exec("INSERT INTO goods (name, qty) VALUES ('Чайник', 3), ('Утюг', 0)", &[]).unwrap();
        db
    }

    fn count(db: &Database) -> i64 {
        db.query("SELECT COUNT(*) FROM goods").fetch_one().unwrap().get(0usize).unwrap()
    }

    fn rows(o: Result<Outcome<'_>, String>) -> ResultSet {
        match o {
            Ok(Outcome::Rows { rows }) => rows,
            Ok(Outcome::Pending { .. }) => panic!("ожидалось чтение"),
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn read_returns_rows_with_limit() {
        let db = base();
        let r = rows(execute(&db, "SELECT name, qty FROM goods ORDER BY name;"));
        assert_eq!(r.columns().iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["name", "qty"]);
        assert_eq!(r.rows[0].values(), &[SqlValue::Text("Утюг".into()), SqlValue::Int(0)]);
        assert!(!r.truncated);
        let r = rows(execute(&db, "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 5000) SELECT i FROM n"));
        assert_eq!((r.len(), r.truncated), (MAX_ROWS, true));
        assert_eq!(rows(execute(&db, "PRAGMA table_info(goods)")).len(), 3);
    }

    #[test]
    fn errors_are_readable() {
        let db = base();
        let e = |sql: &str| execute(&db, sql).err().unwrap();
        assert!(e("SELECT * FROM nope").contains("nope"));
        assert!(execute(&db, "  ").is_err());
        assert!(e("SELECT 1; SELECT 2").contains("по одному"));
        assert!(e("SELECT 1; DELETE FROM goods").contains("Не смешивайте"));
        assert!(e("COMMIT").starts_with("COMMIT:"));
        assert!(e("SELECT * FROM goods WHERE id = :id").contains(":id"), "параметры в консоли не задаются");
        assert_eq!(count(&db), 2);
    }

    #[test]
    fn changes_wait_for_apply_or_cancel() {
        let db = base();
        let Ok(Outcome::Pending { tx, changed, schema, statements }) =
            execute(&db, "UPDATE goods SET qty = qty + 1; DELETE FROM goods WHERE name = 'Утюг'")
        else {
            panic!()
        };
        assert_eq!((changed, schema, statements), (3, false, 2));
        assert_eq!(count(&db), 1, "внутри транзакции изменения видны");
        finish(tx, false).unwrap();
        assert_eq!(count(&db), 2, "«Отменить» вернул всё");
        let Ok(Outcome::Pending { tx, schema, .. }) = execute(&db, "CREATE TABLE readers (name TEXT); INSERT INTO readers VALUES ('Аня')") else {
            panic!()
        };
        assert!(schema);
        finish(tx, true).unwrap();
        let names: Vec<String> = super::super::schema(&db).unwrap().into_iter().map(|t| format!("{}: {}", t.name, t.columns.join(", "))).collect();
        assert_eq!(names, vec!["goods: id INTEGER, name TEXT, qty INTEGER", "readers: name TEXT"]);
        // Ошибка во второй команде откатывает и первую.
        let e = execute(&db, "DELETE FROM goods; INSERT INTO nope VALUES (1)").err().unwrap();
        assert!(e.contains("nope") && e.contains("INSERT INTO nope"), "{e}");
        assert_eq!(count(&db), 2);
        assert!(!db.in_transaction());
        // Вопрос брошен (транзакция удалена без ответа) — тоже откат.
        let Ok(Outcome::Pending { .. }) = execute(&db, "DELETE FROM goods") else { panic!() };
        assert_eq!(count(&db), 2);
    }
}
