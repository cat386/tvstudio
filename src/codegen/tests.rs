use super::*;
use crate::model::{about_form, Dependency};

#[test]
fn generates_form_code() {
    let dir = std::env::temp_dir().join(format!("tvs_cg_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tv = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("tvision-rs");
    let p = Project::create(&dir, "demo_app", &Dependency::Path(tv.display().to_string())).unwrap();
    let mut f = about_form("x");
    let mut i = f.new_control(Kind::InputLine, 3, 6);
    i.validator = "range:1..9".into();
    i.history = 3;
    f.controls.push(i);
    let code = form_rs(&p, &f);
    assert!(code.contains("pub struct AboutData"));
    assert!(code.contains("RangeValidator::new(1, 9)"));
    assert!(code.contains("History::new("));
    let ui = ui_rs(&p, &[f.clone()]);
    assert!(ui.contains("pub const ABOUT: u16 = 100;"));
    assert!(ui.contains("crate::forms::about::run"));
    assert!(check_project(&p, &[f.clone()]).is_empty());
    // Та же форма как окно: build() → Window, open()/read() вместо run().
    f.class = FormClass::Window;
    f.number = 3;
    f.resizable = false;
    let code = form_rs(&p, &f);
    assert!(code.contains("pub fn build() -> (Window, AboutIds)"));
    assert!(code.contains("Window::new(") && code.contains(", 3);"));
    assert!(code.contains("d.flags = wf::MOVE | wf::CLOSE;"));
    assert!(code.contains("d.group.vs.options |= of::CENTERED;"));
    assert!(code.contains("pub fn open(") && code.contains("pub fn read(") && !code.contains("pub fn run("));
    let ui = ui_rs(&p, &[f.clone()]);
    assert!(ui.contains("crate::forms::about::open(app"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn line_code_roundtrip() {
    let dir = std::env::temp_dir().join(format!("tvs_cg_line_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tv = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("tvision-rs");
    let p = Project::create(&dir, "line_app", &Dependency::Path(tv.display().to_string())).unwrap();
    let mut f = about_form("x");
    let mut h = f.new_control(Kind::Line, 1, 5);
    h.double = true;
    h.to_frame = true;
    f.controls.push(h);
    let mut v = f.new_control(Kind::Line, 10, 1);
    v.vertical = true;
    v.w = 1;
    v.h = 4;
    f.controls.push(v);
    let code = form_rs(&p, &f);
    assert!(code.contains("Line::horizontal(") && code.contains(".double().to_frame()"), "{code}");
    assert!(code.contains("Line::vertical("), "{code}");
    let x = crate::formextract::extract(&code, &std::collections::HashMap::new());
    let g = &x[0].form;
    let lines: Vec<_> = g.controls.iter().filter(|c| c.kind == Kind::Line).collect();
    assert_eq!(lines.len(), 2);
    assert!(!lines[0].vertical && lines[0].double && lines[0].to_frame);
    assert_eq!((lines[0].x, lines[0].y, lines[0].w, lines[0].h), (1, 5, 20, 1));
    assert!(lines[1].vertical && !lines[1].double && !lines[1].to_frame);
    assert_eq!((lines[1].x, lines[1].y, lines[1].w, lines[1].h), (10, 1, 1, 4));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn incremental_codegen_skips_unchanged() {
    let dir = std::env::temp_dir().join(format!("tvs_cg_incr_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tv = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("tvision-rs");
    let p = Project::create(&dir, "incr_app", &Dependency::Path(tv.display().to_string())).unwrap();
    let f = about_form("x");
    let first = generate_all(&p, std::slice::from_ref(&f)).unwrap();
    assert!(!first.is_empty());
    let ui = p.dir.join("src/ui.rs");
    let body = std::fs::read_to_string(&ui).unwrap();
    assert!(body.lines().nth(1).unwrap().starts_with(DIGEST_MARK));
    let second = generate_all(&p, &[f]).unwrap();
    assert!(second.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn add_codegen_digest_replaces_stamp() {
    let raw = format!("{GENERATED_MARK}\n// old\nfoo();\n");
    let d = 0xabcd_u64;
    let stamped = add_codegen_digest(&raw, d);
    assert!(stamped.contains(&format!("{DIGEST_MARK} {d:016x}")));
    let again = add_codegen_digest(&stamped, d);
    assert_eq!(stamped, again);
}

/// Пароль у строки ввода, ползунок и поле даты: код формы и обратно
/// («Формы из кода» восстанавливают те же свойства).
#[test]
fn password_slider_and_date_code_roundtrip() {
    let dir = std::env::temp_dir().join(format!("tvs_cg_new_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tv = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("tvision-rs");
    let p = Project::create(&dir, "new_app", &Dependency::Path(tv.display().to_string())).unwrap();
    let mut f = about_form("x");
    let mut pw = f.new_control(Kind::InputLine, 2, 2);
    pw.password = true;
    f.controls.push(pw);
    let mut s = f.new_control(Kind::Slider, 2, 4);
    (s.min, s.max, s.value, s.step, s.text) = (10, 200, 50, 5, "%".into());
    f.controls.push(s);
    let mut dt = f.new_control(Kind::DatePicker, 2, 6);
    dt.text = "2026-12-03".into();
    f.controls.push(dt);
    let today = f.new_control(Kind::DatePicker, 20, 6);
    f.controls.push(today);
    let code = form_rs(&p, &f);
    assert!(code.contains(".password()"), "{code}");
    assert!(code.contains("Slider::new(") && code.contains(".with_value(50).with_step(5, 19).with_suffix(\"%\")"), "{code}");
    assert!(code.contains("Date::new(2026, 12, 3).unwrap_or_else(Date::today)") && code.contains("Date::today())"), "{code}");
    // Поля данных: ползунок — i64, дата — String.
    assert!(code.contains(": i64,") && code.matches(": String,").count() >= 3, "{code}");
    let x = crate::formextract::extract(&code, &std::collections::HashMap::new());
    let g = &x[0].form;
    let find = |k: Kind| g.controls.iter().filter(|c| c.kind == k).cloned().collect::<Vec<_>>();
    assert!(find(Kind::InputLine)[0].password);
    let sl = &find(Kind::Slider)[0];
    assert_eq!((sl.min, sl.max, sl.value, sl.step, sl.text.as_str()), (10, 200, 50, 5, "%"));
    let dates = find(Kind::DatePicker);
    assert_eq!(dates.iter().map(|d| d.text.as_str()).collect::<Vec<_>>(), vec!["2026-12-03", ""]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Проверка проекта видит таблицы данных: неизвестную таблицу у команды,
/// повтор таблиц, номер окна, занятый формой, и номер команды 180–182.
#[test]
fn check_project_data_tables() {
    use crate::model::{Action, CommandDef, DataField, DataKind, DataTable};
    let dir = std::env::temp_dir().join(format!("tvs_cg_data_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tv = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("tvision-rs");
    let mut p = Project::create(&dir, "store", &Dependency::Path(tv.display().to_string())).unwrap();
    let mut t = DataTable::new("goods", "Товары");
    t.number = 2;
    t.fields.push(DataField::new("name", "~И~мя", DataKind::Text));
    p.data = vec![t.clone()];
    let cmd = |name: &str, value: u16, action: Action| CommandDef { name: name.into(), value, action, comment: String::new() };
    p.app.commands.push(cmd("GOODS", 101, Action::Table("goods".into())));
    let mut win = about_form("x");
    win.class = FormClass::Window;
    win.number = 3;
    assert!(check_project(&p, &[win.clone()]).is_empty(), "{:?}", check_project(&p, &[win.clone()]));
    p.data.push(t);
    p.app.commands.push(cmd("LOST", 102, Action::Table("lost".into())));
    p.app.commands.push(cmd("CLASH", 181, Action::None));
    win.number = 2;
    let w = check_project(&p, &[win]).join("\n");
    for part in [
        "таблица «goods» повторяется",
        "нет таблицы данных «lost»",
        "номер 181 занят стандартной командой mvc::CM_RECORD_EDIT",
        "номер окна 2 уже у: форма about",
    ] {
        assert!(w.contains(part), "нет «{part}» в:\n{w}");
    }
    // ui.rs: модуль data, открытие таблицы, команды записей, idle.
    let ui = ui_rs(&p, &[]);
    for part in [
        "pub mod data;",
        "cmd::GOODS => {
            data::open_goods(app);",
        "// cmd::LOST: таблицы данных «lost» нет в проекте",
        "mvc::CM_RECORD_ADD | mvc::CM_RECORD_EDIT | mvc::CM_RECORD_DELETE => data::handle_command(app, command),",
        "pub fn idle(app: &mut Program) {
    data::idle(app);",
        "data::init_from_args();",
    ] {
        assert!(
            ui.contains(part),
            "нет «{part}» в:
{ui}"
        );
    }
    // main.rs без ui::idle — замечание со строкой для вставки.
    std::fs::write(
        p.dir.join("src").join("main.rs"),
        "fn main() {}
",
    )
    .unwrap();
    assert!(check_project(&p, &[]).iter().any(|w| w.contains("fn idle(&mut self, app: &mut Program) { ui::idle(app); }")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Признак sqlite у зависимости tvision-rs: добавить, не повторить, убрать.
#[test]
fn sqlite_feature_toggles_dependency() {
    let base = "[package]\nname = \"x\"\n\n[dependencies]\ntvision-rs = { git = \"https://example.org/tv\", rev = \"b595371\" }\n";
    let on = sqlite_feature(base, true).unwrap().unwrap();
    assert!(on.contains("tvision-rs = { git = \"https://example.org/tv\", rev = \"b595371\", features = [\"sqlite\"] }\n"), "{on}");
    assert_eq!(sqlite_feature(&on, true).unwrap(), None);
    assert_eq!(sqlite_feature(&on, false).unwrap().unwrap(), base);
    assert_eq!(sqlite_feature(base, false).unwrap(), None);
    // Свои признаки сохраняются.
    let own = base.replace("rev = \"b595371\"", "features = [\"serde\"]");
    let on = sqlite_feature(&own, true).unwrap().unwrap();
    assert!(on.contains("features = [\"serde\", \"sqlite\"]"), "{on}");
    assert_eq!(sqlite_feature(&on, false).unwrap().unwrap(), own);
    // Версия строкой превращается в таблицу.
    let v = sqlite_feature("[dependencies]\ntvision-rs = \"0.1\"\n", true).unwrap().unwrap();
    assert_eq!(v, "[dependencies]\ntvision-rs = { version = \"0.1\", features = [\"sqlite\"] }\n");
    // Нет строки: включить нельзя (ошибка), выключать нечего.
    assert!(sqlite_feature("[dependencies]\n", true).is_err());
    assert_eq!(sqlite_feature("[dependencies]\n", false).unwrap(), None);
}

/// Текст ui/data.rs: схема по полям, проверки, открытие окна.
#[test]
fn data_rs_has_schema_checks_and_open() {
    use crate::model::{DataField, DataKind, DataTable};
    let tv = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("tvision-rs");
    let dir = std::env::temp_dir().join(format!("tvs_cg_datars_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut p = Project::create(&dir, "store", &Dependency::Path(tv.display().to_string())).unwrap();
    let mut t = DataTable::new("goods", "Товары");
    t.number = 1;
    let mut name = DataField::new("name", "~Н~аименование", DataKind::Text);
    (name.required, name.width, name.max_len) = (true, 28, 80);
    let mut sku = DataField::new("sku", "~А~ртикул", DataKind::Text);
    sku.check = "picture:###-####".into();
    let mut qty = DataField::new("qty", "К~о~л-во", DataKind::Int);
    qty.check = "range:0..1000".into();
    t.fields = vec![
        name,
        sku,
        qty,
        DataField::new("unit", "~Е~д.", DataKind::Choice(vec!["шт".into(), "кг".into()])),
        DataField::new("order", "Под ~з~аказ", DataKind::Bool),
        DataField::new("since", "~Д~ата", DataKind::Date),
    ];
    p.data = vec![t];
    let code = data_rs(&p, &[]);
    for part in [
        "pub fn goods_schema() -> Schema {",
        "Field::text(\"name\", \"~Н~аименование\").required().width(28).max_len(80),",
        "Field::text(\"sku\", \"~А~ртикул\").check(check_goods_sku, \"Поле «Артикул» заполняется по образцу ###-####.\"),",
        "fn check_goods_sku(s: &str) -> bool {\n    PictureValidator::new(\"###-####\", false).is_valid(s)\n}",
        "RangeValidator::new(0, 1000).is_valid(s)",
        "Field::choice(\"unit\", \"~Е~д.\", &[\"шт\", \"кг\"]),",
        "Field::bool(\"order\", \"Под ~з~аказ\"),",
        "Field::text(\"since\", \"~Д~ата\").width(10).max_len(10).check(check_goods_since,",
        "pub fn open_goods(app: &mut Program) {\n    let r = show_table(app, \"goods\", goods_schema(), \"data/goods.json\", \"Товары\", 1, None);",
    ] {
        assert!(code.contains(part), "нет «{part}» в:\n{code}");
    }
    // generate_all: файл ui/data.rs; .db включает sqlite в Cargo.toml, без таблиц всё убирается.
    p.data[0].file = "data/goods.db".into();
    let changed = generate_all(&p, &[]).unwrap();
    assert!(changed.iter().any(|c| c.ends_with("data.rs")) && changed.iter().any(|c| c.ends_with("Cargo.toml")), "{changed:?}");
    assert!(std::fs::read_to_string(p.dir.join("Cargo.toml")).unwrap().contains("features = [\"sqlite\"]"));
    p.data.clear();
    generate_all(&p, &[]).unwrap();
    assert!(!p.dir.join("src").join("ui").join("data.rs").exists());
    assert!(!std::fs::read_to_string(p.dir.join("Cargo.toml")).unwrap().contains("sqlite"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// С формой правки data.rs переводит запись в данные формы и обратно.
#[test]
fn data_rs_with_edit_form() {
    use crate::model::{DataEditor, DataField, DataKind, DataTable};
    let tv = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("tvision-rs");
    let dir = std::env::temp_dir().join(format!("tvs_cg_dataform_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut p = Project::create(&dir, "store", &Dependency::Path(tv.display().to_string())).unwrap();
    let mut t = DataTable::new("goods", "Товары");
    t.fields = vec![
        DataField::new("name", "~Н~аименование", DataKind::Text),
        DataField::new("unit", "~Е~д.", DataKind::Choice(vec!["шт".into(), "кг".into()])),
        DataField::new("order", "Под ~з~аказ", DataKind::Bool),
        DataField::new("since", "~Д~ата", DataKind::Date),
        DataField::new("note", "~П~римечание", DataKind::Text),
    ];
    let mut form = t.edit_form();
    form.controls.retain(|c| c.name != "note" && c.name != "lbl_note");
    t.editor = DataEditor::Form(form.name.clone());
    p.data = vec![t];
    let code = data_rs(&p, std::slice::from_ref(&form));
    for part in [
        "fn edit_goods(app: &mut Program, schema: &Schema, rec: &Record) -> Option<Record> {",
        "use crate::forms::goods_edit as form;",
        "let mut d = form::GoodsEditData::default();",
        "d.name = rec.get(0).to_text();",
        "d.unit = f[1].options().iter().position(|o| Some(o.as_str()) == rec.get(1).as_str()).unwrap_or(0) as u32;",
        "d.order = u32::from(rec.get(2).as_bool());",
        "if !rec.get(3).to_text().is_empty() {",
        "f[0].parse(&d.name)?,",
        "f[2].parse(if d.order & 1 != 0 { \"1\" } else { \"0\" })?,",
        "rec.get(4).clone(),",
        "\"Товары\", 0, Some(edit_goods));",
    ] {
        assert!(code.contains(part), "нет «{part}» в:\n{code}");
    }
    // Формы нет в проекте — автодиалог.
    assert!(data_rs(&p, &[]).contains("\"Товары\", 0, None);"));
    let _ = std::fs::remove_dir_all(&dir);
}
