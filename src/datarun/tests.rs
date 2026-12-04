use super::*;
use crate::model::DataField;

fn goods() -> DataTable {
    let mut t = DataTable::new("goods", "Товары");
    let mut name = DataField::new("name", "~Н~аименование", DataKind::Text);
    name.required = true;
    let mut sku = DataField::new("sku", "~А~ртикул", DataKind::Text);
    sku.check = "picture:###-####".into();
    let mut qty = DataField::new("qty", "К~о~л-во", DataKind::Int);
    qty.check = "range:0..100".into();
    t.fields = vec![
        name,
        sku,
        qty,
        DataField::new("unit", "~Е~д.", DataKind::Choice(vec!["шт".into(), "кг".into()])),
        DataField::new("order", "Под ~з~аказ", DataKind::Bool),
        DataField::new("since", "~Д~ата", DataKind::Date),
    ];
    t
}

#[test]
fn dates() {
    assert!(is_date("2026-12-04") && is_date("2024-02-29"));
    assert!(!is_date("2025-02-29") && !is_date("2026-13-01") && !is_date("04.12.2026") && !is_date("2026-1-01"));
}

/// Схема студии проверяет так же, как сгенерированный код: те же
/// сообщения, обязательность, варианты, дата.
#[test]
fn schema_of_checks_like_generated_code() {
    let s = schema_of(&goods());
    let f = &s.fields;
    assert_eq!(f.len(), 6);
    assert!(f[0].parse("").unwrap_err().contains("заполнить"));
    assert!(f[1].parse("123-4567").is_ok());
    assert_eq!(f[1].parse("12").unwrap_err(), "Поле «Артикул» заполняется по образцу ###-####.");
    assert!(f[2].parse("50").is_ok());
    assert_eq!(f[2].parse("500").unwrap_err(), "В поле «Кол-во» нужно число от 0 до 100.");
    assert!(f[3].parse("кг").is_ok() && f[3].parse("л").is_err());
    assert!(f[5].parse("2026-12-04").is_ok());
    assert!(f[5].parse("4 декабря").unwrap_err().contains("ГГГГ-ММ-ДД"));
    assert!(f[5].parse("").is_ok(), "пустая дата — можно, поле не обязательное");
    assert_eq!(f[5].width, 10);
    // Одинаковые проверки делят ячейку пула; вторая таблица не ломает первую.
    let again = schema_of(&goods());
    assert_eq!(again.fields[1].parse("12").unwrap_err(), "Поле «Артикул» заполняется по образцу ###-####.");
    assert!(f[1].parse("123-4567").is_ok());
}

/// Записи пишутся в файл таблицы от каталога проекта; .db — в базу SQLite
/// (студия без признака `sqlite` — понятная ошибка).
#[test]
fn open_model_writes_project_file() {
    let dir = std::env::temp_dir().join(format!("tvs_datarun_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let t = goods();
    let m = open_model(&dir, &t).unwrap();
    let mut rec = m.borrow().schema().new_record();
    rec.values[0] = Data::Text("Чайник".into());
    m.borrow_mut().add(rec).unwrap();
    let text = std::fs::read_to_string(dir.join("data").join("goods.json")).unwrap();
    assert!(text.contains("Чайник"), "{text}");
    assert_eq!(open_model(&dir, &t).unwrap().borrow().len(), 1);
    let mut db = goods();
    db.file = "data/goods.db".into();
    let opened = open_model(&dir, &db);
    assert_eq!(opened.is_ok(), cfg!(feature = "sqlite"), "{:?}", opened.as_ref().err());
    match opened {
        Ok(m) => {
            let mut rec = m.borrow().schema().new_record();
            rec.values[0] = Data::Text("Утюг".into());
            m.borrow_mut().add(rec).unwrap();
            drop(m);
            assert_eq!(open_model(&dir, &db).unwrap().borrow().records()[0].text(0), "Утюг");
        }
        Err(e) => {
            assert!(e.contains("SQLite") && e.contains("--no-default-features"), "{e}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Ins / Enter / Del и двойной щелчок окна записей — команды студии
/// CM_DATA_*, а не 180–182 (в студии это вставка элементов дизайнера).
#[test]
fn data_window_keys_become_studio_commands() {
    struct Seen(Vec<u16>);
    impl AppHandler for Seen {
        fn handle_event(&mut self, _app: &mut Program, ev: &mut Event) {
            if let Some(c) = ev.command() {
                self.0.push(c);
            }
        }
    }
    let dir = std::env::temp_dir().join(format!("tvs_datawin_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let t = goods();
    let mut app = Program::new(Box::new(tvision::platform::HeadlessBackend::new(80, 25)), None, None);
    let r = app.desktop().group.vs.extent();
    app.insert_window(DataWindow::new(r, &t, open_model(&dir, &t).unwrap()));
    let mut seen = Seen(Vec::new());
    for k in [Key::Ins, Key::Enter, Key::Del] {
        app.put_event(Event::KeyDown(KeyEvent::new(k, Mods::NONE)));
        app.pump(&mut seen);
        app.pump(&mut seen);
    }
    let ours: Vec<u16> = seen.0.iter().copied().filter(|c| (CM_DATA_ADD..=CM_DATA_DEL).contains(c) || (180..=182).contains(c)).collect();
    assert_eq!(ours, vec![CM_DATA_ADD, CM_DATA_EDIT, CM_DATA_DEL]);
    let _ = std::fs::remove_dir_all(&dir);
}
