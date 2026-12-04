use super::*;
use std::path::PathBuf;
use tvision::platform::HeadlessBackend;

/// Пустой временный каталог теста.
fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("data_json_{name}_{}", std::process::id()));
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
    let s = ui::data::goods_schema();
    let f = |n: &str| &s.fields[s.index_of(n).unwrap()];
    assert!(f("name").parse("").is_err(), "наименование обязательно");
    assert!(f("sku").parse("123-4567").is_ok());
    assert!(f("sku").parse("12-34").is_err(), "артикул по маске ###-####");
    assert!(f("qty").parse("-1").is_err(), "кол-во 0..100000");
    assert!(f("unit").parse("ящик").is_err(), "единица — из списка");
    assert!(ui::data::suppliers_schema().fields[3].parse("2026-02-30").is_err(), "дата ГГГГ-ММ-ДД");
}

#[test]
fn records_survive_reopen() {
    let file = temp("reopen").join("goods.json");
    let open = || Model::open(ui::data::goods_schema(), open_storage(&file).unwrap()).unwrap();
    let mut m = open();
    let s = m.schema().clone();
    let values = ["Сахар", "410-0007", "10", "95.5", "кг", "1"].iter().zip(&s.fields).map(|(v, f)| f.parse(v).unwrap()).collect();
    m.add(Record::new(values)).unwrap();
    drop(m);
    let m = open();
    assert_eq!(m.len(), 1);
    assert_eq!(m.records()[0].text(0), "Сахар");
    assert_eq!(summary(&m), "\x03Товаров: 1, под заказ: 1\n\x03Всего штук: 10\n\x03На сумму: 955.00");
}

/// Окно «Товары» с образцами; Ins — форма goods_edit, запись ложится в файл.
#[test]
fn window_adds_record_through_form() {
    std::env::set_current_dir(temp("window")).unwrap();
    seed().unwrap();
    let mut app = Program::new(Box::new(HeadlessBackend::new(100, 30)), Some(ui::menu_bar()), Some(ui::status_line()));
    ui::setup();
    ui::startup(&mut app);
    app.put_event(key(Key::F(3)));
    pump(&mut app);
    app.redraw();
    let s = app.screen_text();
    assert!(s.contains("Товары") && s.contains("Чайник электрический") && s.contains("64990"), "{s}");
    assert!(app.command_enabled(mvc::CM_RECORD_EDIT));
    // Ins (строка состояния) → форма: поля по порядку Tab, затем OK.
    app.put_event(key(Key::Ins));
    typed(&mut app, "Кофе молотый");
    app.put_event(key(Key::Tab));
    typed(&mut app, "620-0100");
    app.put_event(key(Key::Tab));
    typed(&mut app, "30");
    app.put_event(key(Key::Tab));
    typed(&mut app, "450");
    app.put_event(Event::command_event(cm::OK));
    pump(&mut app);
    let m = ui::data::model("goods").unwrap();
    assert_eq!(m.borrow().len(), 6);
    let reread = Model::open(ui::data::goods_schema(), open_storage("data/goods.json").unwrap()).unwrap();
    let last = reread.records().iter().find(|r| r.text(0) == "Кофе молотый").expect("запись в файле");
    assert_eq!((last.text(1), last.text(2), last.text(4)), ("620-0100".into(), "30".into(), "шт".into()));
}
