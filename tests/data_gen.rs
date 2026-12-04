//! «Мастер данных», этап 2 (docs/plan-data-wizard.md): сгенерированный код
//! таблиц данных собирается и работает.
//!
//! Тест создаёт проект TV Studio с таблицей «Товары», генерирует код
//! (`ui.rs`, `ui/data.rs`, формы; для `.db` — признак `sqlite` в Cargo.toml),
//! собирает программу cargo и запускает её дважды на невидимом терминале:
//! первый запуск добавляет запись через автодиалог, второй проверяет, что
//! запись пережила перезапуск. Файл данных ищется в каталоге из аргумента
//! `--data`. Отдельно для JSON и для SQLite.
//!
//! ```text
//! cargo test --test data_gen -- --ignored
//! ```

use std::path::PathBuf;
use std::process::Command;

use tvstudio::codegen;
use tvstudio::model::{DataEditor, DataField, DataKind, DataTable, Dependency, Form, Project};

fn tvision_path() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("tvision-rs").canonicalize().unwrap().display().to_string();
    p.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(p)
}

/// `src/main.rs`: каркас студии (`ui::handle_command`, `ui::idle`) плюс
/// сценарий на невидимом терминале. PROTO_SCRIPT — сценарий, PROTO_OUT — отчёт.
const MAIN_RS: &str = r##"mod forms;
mod ui;

use tvision::*;

struct App;

impl AppHandler for App {
    fn handle_event(&mut self, app: &mut Program, ev: &mut Event) {
        let Some(command) = ev.command() else { return };
        if ui::handle_command(app, command) {
            ev.clear();
        }
    }

    fn idle(&mut self, app: &mut Program) {
        ui::idle(app);
    }
}

fn key(c: char) -> Event {
    Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE))
}

fn typed(app: &mut Program, s: &str) {
    for c in s.chars() {
        app.put_event(key(c));
    }
}

fn tab(app: &mut Program) {
    app.put_event(Event::KeyDown(KeyEvent::new(Key::Tab, Mods::NONE)));
}

fn states(app: &Program) -> String {
    [mvc::CM_RECORD_ADD, mvc::CM_RECORD_EDIT, mvc::CM_RECORD_DELETE]
        .iter()
        .map(|&c| if app.command_enabled(c) { "1" } else { "0" })
        .collect()
}

fn count() -> usize {
    ui::data::model("goods").map(|m| m.borrow().len()).unwrap_or(usize::MAX)
}

fn dump() -> Vec<String> {
    let Some(m) = ui::data::model("goods") else { return Vec::new() };
    let m = m.borrow();
    let n = m.schema().fields.len();
    m.records().iter().map(|r| (0..n).map(|i| r.text(i)).collect::<Vec<_>>().join("|")).collect()
}

fn scripted(script: &str, out: &str) -> std::io::Result<()> {
    let backend = platform::HeadlessBackend::new(100, 30);
    let mut app = Program::new(Box::new(backend), Some(ui::menu_bar()), Some(ui::status_line()));
    ui::startup(&mut app);
    let mut st = App;
    let mut report = Vec::new();
    let pump = |app: &mut Program, st: &mut App| {
        for _ in 0..4 {
            app.pump(st);
        }
    };
    pump(&mut app, &mut st);
    report.push(format!("before_open={}", states(&app)));
    app.put_event(Event::command_event(ui::cmd::OPEN_GOODS));
    pump(&mut app, &mut st);
    report.push(format!("opened={}", states(&app)));
    report.push(format!("count={}", count()));
    if script == "add" {
        // Ins из строки состояния → «новая запись»: поля по порядку схемы.
        app.put_event(Event::KeyDown(KeyEvent::new(Key::Ins, Mods::NONE)));
        typed(&mut app, "Чайник");
        tab(&mut app);
        typed(&mut app, "123-4567");
        tab(&mut app);
        typed(&mut app, "12");
        tab(&mut app);
        typed(&mut app, "2490.5");
        // Автодиалог: дата — строка ввода; в форме — поле даты (сегодня).
        if std::env::var("PROTO_FORM").is_err() {
            tab(&mut app);
            tab(&mut app);
            tab(&mut app);
            typed(&mut app, "2026-12-04");
        }
        app.put_event(Event::command_event(cm::OK));
        pump(&mut app, &mut st);
        report.push(format!("added={}", states(&app)));
        report.push(format!("count={}", count()));
        // Повторное открытие не плодит окна.
        app.put_event(Event::command_event(ui::cmd::OPEN_GOODS));
        pump(&mut app, &mut st);
    }
    for r in dump() {
        report.push(format!("row={r}"));
    }
    app.redraw();
    report.push(format!("screen=\n{}", app.screen().to_text()));
    std::fs::write(out, report.join("\n"))
}

fn main() -> std::io::Result<()> {
    ui::setup();
    if let (Ok(script), Ok(out)) = (std::env::var("PROTO_SCRIPT"), std::env::var("PROTO_OUT")) {
        return scripted(&script, &out);
    }
    let mut app = Program::with_terminal(Some(ui::menu_bar()), Some(ui::status_line()))?;
    ui::startup(&mut app);
    app.run(&mut App);
    Ok(())
}
"##;

/// Таблица «Товары» учебного «Склада».
fn goods(ext: &str) -> DataTable {
    let mut t = DataTable::new("goods", "Товары");
    t.file = format!("data/goods.{ext}");
    t.number = 1;
    let mut name = DataField::new("name", "~Н~аименование", DataKind::Text);
    (name.required, name.width, name.max_len) = (true, 28, 80);
    let mut sku = DataField::new("sku", "~А~ртикул", DataKind::Text);
    (sku.width, sku.check) = (10, "picture:###-####".into());
    let mut qty = DataField::new("qty", "К~о~л-во", DataKind::Int);
    qty.check = "range:0..100000".into();
    t.fields = vec![
        name,
        sku,
        qty,
        DataField::new("price", "~Ц~ена", DataKind::Real),
        DataField::new("unit", "~Е~д.", DataKind::Choice(vec!["шт".into(), "кг".into(), "л".into()])),
        DataField::new("order", "Под ~з~аказ", DataKind::Bool),
        DataField::new("since", "~Д~ата", DataKind::Date),
    ];
    t
}

/// `with_form` — правка записи формой `goods_edit`, созданной по таблице.
fn run_gen(ext: &str, with_form: bool) {
    // Варианты собираются в общий каталог target: по очереди, иначе один
    // запускал бы программу, только что собранную другим.
    static BUILD: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _lock = BUILD.lock().unwrap_or_else(|e| e.into_inner());
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("data_gen_{ext}{}", if with_form { "_form" } else { "" }));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut p = Project::create(&base, "sklad", &Dependency::Path(tvision_path())).unwrap();
    p.app.title = "Склад".into();
    let mut t = goods(ext);
    assert_eq!(p.app.add_table_ui(&t), "OPEN_GOODS");
    if with_form {
        let f = t.edit_form();
        f.save(&p.form_path(&f.name)).unwrap();
        p.forms.push(f.name.clone());
        t.editor = DataEditor::Form(f.name);
    }
    p.data.push(t);
    p.save().unwrap();

    let forms: Vec<Form> = p.forms.iter().map(|n| Form::load(&p.form_path(n)).unwrap()).collect();
    let warnings = codegen::check_project(&p, &forms);
    assert!(warnings.is_empty(), "{warnings:?}");
    let changed = codegen::generate_all(&p, &forms).unwrap();
    assert!(changed.iter().any(|c| c.ends_with("data.rs")), "{changed:?}");
    let data_rs = std::fs::read_to_string(p.dir.join("src").join("ui").join("data.rs")).unwrap();
    assert_eq!(data_rs.contains("Some(edit_goods)"), with_form);
    assert_eq!(changed.iter().any(|c| c.ends_with("Cargo.toml")), ext == "db", "{changed:?}");
    std::fs::write(p.dir.join("src").join("main.rs"), MAIN_RS).unwrap();

    let data_dir = base.join("files");
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("data_gen_target");
    let run = |script: &str| -> String {
        let out = base.join(format!("{script}.txt"));
        let st = Command::new("cargo")
            .args(["run", "--quiet", "--", "--data"])
            .arg(&data_dir)
            .current_dir(&p.dir)
            .env("CARGO_TARGET_DIR", &target)
            .env("PROTO_SCRIPT", script)
            .env("PROTO_OUT", &out)
            .envs(with_form.then_some(("PROTO_FORM", "1")))
            .status()
            .unwrap();
        assert!(st.success(), "сборка или запуск ({ext}, {script})");
        std::fs::read_to_string(out).unwrap()
    };

    let first = run("add");
    eprintln!("--- {ext}: add ---\n{first}");
    // До открытия окна команды записей запрещены; в пустой таблице можно
    // только добавить; после добавления — всё.
    let row = if with_form { "row=Чайник|123-4567|12|2490.5|шт|0|20" } else { "row=Чайник|123-4567|12|2490.5|шт|0|2026-12-04" };
    assert!(first.contains("before_open=000"), "{first}");
    assert!(first.contains("opened=100"), "{first}");
    assert!(first.contains("added=111"), "{first}");
    assert!(first.contains("count=1"), "{first}");
    assert!(first.contains(row), "{first}");

    let second = run("check");
    eprintln!("--- {ext}: check ---\n{second}");
    assert!(second.contains("opened=111"), "{second}");
    assert!(second.contains("count=1"), "{second}");
    assert!(second.contains(row), "{second}");
    let file = data_dir.join("data").join(format!("goods.{ext}"));
    assert!(file.exists(), "{}", file.display());
    assert!(!p.dir.join("data").exists(), "файл данных должен лечь в каталог --data");
}

#[test]
#[ignore]
fn data_gen_json() {
    run_gen("json", false);
}

#[test]
#[ignore]
fn data_gen_json_form() {
    run_gen("json", true);
}

#[test]
#[ignore]
fn data_gen_sqlite() {
    run_gen("db", false);
}
