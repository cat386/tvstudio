use super::*;
use std::path::PathBuf;
use tvision::platform::HeadlessBackend;

/// Пустой временный каталог теста.
fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("data_sqlite_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn key(k: Key) -> Event {
    Event::KeyDown(KeyEvent::new(k, Mods::NONE))
}

fn typed(app: &mut Program, s: &str) {
    for c in s.chars() {
        app.put_event(key(Key::Char(c)));
    }
}

fn pump(app: &mut Program) {
    for _ in 0..4 {
        app.pump(&mut App);
    }
}

#[test]
fn schema_checks_fields() {
    let s = ui::data::books_schema();
    let f = |n: &str| &s.fields[s.index_of(n).unwrap()];
    assert!(f("title").parse(" ").is_err(), "название обязательно");
    assert!(f("year").parse("1200").is_err(), "год 1450..2100");
    assert!(f("year").parse("1999").is_ok());
    assert!(f("genre").parse("комикс").is_err(), "жанр — из списка");
    let r = ui::data::readers_schema();
    assert!(r.fields[1].parse("8123344").is_err(), "телефон по маске ###-##-##");
}

/// Две таблицы — в одной базе; записи и отчёт по жанрам переживают
/// повторное открытие.
#[test]
fn two_tables_share_one_database() {
    let db = temp("share").join("library.db");
    let open = |schema: Schema| Model::open(schema, open_storage(&db).unwrap()).unwrap();
    let add = |m: &mut Model, row: &[&str]| {
        let values = m.schema().fields.iter().zip(row).map(|(f, v)| f.parse(v).unwrap()).collect();
        m.add(Record::new(values)).unwrap();
    };
    let mut books = open(ui::data::books_schema());
    for row in SAMPLE_BOOKS {
        add(&mut books, row);
    }
    let mut readers = open(ui::data::readers_schema());
    add(&mut readers, SAMPLE_READERS[0]);
    drop((books, readers));
    assert_eq!(open(ui::data::books_schema()).len(), SAMPLE_BOOKS.len());
    assert_eq!(open(ui::data::readers_schema()).records()[0].text(0), "Иванова Анна");
    let c = Connection::open(&db).unwrap();
    let n = c.query("SELECT COUNT(*) FROM books WHERE genre = 'роман'", &[]).unwrap();
    assert_eq!(n[0][0].as_i64(), Some(2));
}

/// Окно «Книги» с образцами; Ins — автодиалог, запись ложится в базу и
/// видна в отчёте по жанрам.
#[test]
fn window_adds_book_and_report_sees_it() {
    std::env::set_current_dir(temp("window")).unwrap();
    seed().unwrap();
    let mut app = Program::new(Box::new(HeadlessBackend::new(100, 30)), Some(ui::menu_bar()), Some(ui::status_line()));
    ui::setup();
    ui::startup(&mut app);
    app.put_event(key(Key::F(3)));
    pump(&mut app);
    app.redraw();
    let s = app.screen_text();
    assert!(s.contains("Книги") && s.contains("Капитанская дочка") && s.contains("1836"), "{s}");
    // Ins → автодиалог: поля по порядку Tab (жанр — первый вариант), OK.
    app.put_event(key(Key::Ins));
    typed(&mut app, "Война и мир");
    app.put_event(key(Key::Tab));
    typed(&mut app, "Л. Н. Толстой");
    app.put_event(key(Key::Tab));
    typed(&mut app, "1869");
    app.put_event(Event::command_event(cm::OK));
    pump(&mut app);
    assert_eq!(ui::data::model("books").unwrap().borrow().len(), SAMPLE_BOOKS.len() + 1);
    let report = genres_report().unwrap();
    assert!(report.starts_with("роман") && report.contains("  3, на полке 1"), "{report}");
}
