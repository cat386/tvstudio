//! Генерация `src/ui/data.rs` — таблиц данных («Мастер данных», этап 2).
//!
//! По каждой таблице модели: схема записи (`<имя>_schema`), открытие окна
//! (`open_<имя>`). Общие части: хранение контроллеров открытых окон,
//! пересылка команд записей 180–182 (`handle_command`), запрет команд
//! (`idle`), каталог данных из аргумента запуска `--data <каталог>`.
//! Образец — прототип этапа 0 (`tests/data_proto.rs`).

use std::fmt::Write as _;

use crate::model::{camel, control_fits, rust_str, DataEditor, DataField, DataKind, DataTable, Form, FormClass, Kind, Project};

use super::GENERATED_MARK;

/// Код проверки поля: функция `fn(&str) -> bool` и сообщение.
fn check_code(t: &DataTable, f: &DataField) -> Option<(String, String, String)> {
    let title = f.plain_title();
    let fname = format!("check_{}_{}", t.name, f.name);
    if f.kind == DataKind::Date && f.check.trim().is_empty() {
        let body = "is_date(s)".to_string();
        return Some((fname, body, format!("В поле «{title}» нужна дата в виде ГГГГ-ММ-ДД.")));
    }
    let (kind, arg) = f.check.split_once(':')?;
    let (validator, msg) = match kind.trim() {
        "picture" => (format!("PictureValidator::new({}, false)", rust_str(arg)), format!("Поле «{title}» заполняется по образцу {arg}.")),
        "filter" => (format!("FilterValidator::new({})", rust_str(arg)), format!("В поле «{title}» допустимы только символы: {arg}.")),
        "range" => {
            let (a, b) = crate::props::parse_range(arg).ok()?;
            (format!("RangeValidator::new({a}, {b})"), format!("В поле «{title}» нужно число от {a} до {b}."))
        }
        "lookup" => {
            let items: Vec<&str> = arg.split('|').map(str::trim).collect();
            let code: Vec<String> = items.iter().map(|s| rust_str(s)).collect();
            (format!("StringLookupValidator::new(&[{}])", code.join(", ")), format!("Поле «{title}» — одно из: {}.", items.join(", ")))
        }
        _ => return None,
    };
    let mut body = format!("{validator}.is_valid(s)");
    if f.kind == DataKind::Date {
        body = format!("is_date(s) && {body}");
    }
    Some((fname, body, msg))
}

/// Сообщение проверки поля (`None` — у поля нет проверки).
pub fn check_message(f: &DataField) -> Option<String> {
    check_code(&DataTable::new("t", "t"), f).map(|(_, _, m)| m)
}

/// Выражение `Field::…` для поля.
fn field_code(t: &DataTable, f: &DataField) -> String {
    let (name, title) = (rust_str(&f.name), rust_str(&f.title));
    let mut s = match &f.kind {
        DataKind::Text | DataKind::Date => format!("Field::text({name}, {title})"),
        DataKind::Int => format!("Field::int({name}, {title})"),
        DataKind::Real => format!("Field::real({name}, {title})"),
        DataKind::Bool => format!("Field::bool({name}, {title})"),
        DataKind::Choice(o) => {
            let items: Vec<String> = o.iter().filter(|x| !x.trim().is_empty()).map(|x| rust_str(x.trim())).collect();
            format!("Field::choice({name}, {title}, &[{}])", items.join(", "))
        }
    };
    if f.required && !matches!(f.kind, DataKind::Choice(_)) {
        s.push_str(".required()");
    }
    // Ширина: заданная; у даты — по виду значения (не меньше подписи).
    // Иначе ширину выбирает сама библиотека (не меньше подписи).
    if f.width > 0 || f.kind == DataKind::Date {
        let _ = write!(s, ".width({})", f.column_width());
    }
    if f.max_len > 0 {
        let _ = write!(s, ".max_len({})", f.max_len);
    } else if f.kind == DataKind::Date {
        s.push_str(".max_len(10)");
    }
    if let Some((fname, _, msg)) = check_code(t, f) {
        let _ = write!(s, ".check({fname}, {})", rust_str(&msg));
    }
    s
}

/// Форма правки таблицы, если она задана, есть в проекте и это диалог.
/// Иначе — автодиалог (замечание даёт проверка модели).
pub fn edit_form<'a>(t: &DataTable, forms: &'a [Form]) -> Option<&'a Form> {
    let DataEditor::Form(name) = &t.editor else { return None };
    forms.iter().find(|f| &f.name == name && f.class == FormClass::Dialog)
}

/// `edit_<таблица>`: запись → данные формы, показ формы, данные → запись.
/// Поле без подходящего элемента формы сохраняет прежнее значение.
fn form_edit_code(t: &DataTable, f: &Form, s: &mut String) {
    let ty = format!("{}Data", camel(&f.name));
    let control = |fd: &DataField| f.controls.iter().find(|c| c.name == fd.name && control_fits(&fd.kind, c.kind));
    let _ = writeln!(s, "/// Правка записи таблицы «{}» формой `{}`.", t.title, f.name);
    let _ = writeln!(s, "fn edit_{}(app: &mut Program, schema: &Schema, rec: &Record) -> Option<Record> {{", t.name);
    let _ = writeln!(s, "    use crate::forms::{} as form;", f.name);
    s.push_str("    let f = &schema.fields;\n");
    let _ = writeln!(s, "    let mut d = form::{ty}::default();");
    for (i, fd) in t.fields.iter().enumerate() {
        let Some(c) = control(fd) else { continue };
        let n = &fd.name;
        match c.kind {
            Kind::CheckBoxes => {
                let _ = writeln!(s, "    d.{n} = u32::from(rec.get({i}).as_bool());");
            }
            Kind::RadioButtons => {
                let _ =
                    writeln!(s, "    d.{n} = f[{i}].options().iter().position(|o| Some(o.as_str()) == rec.get({i}).as_str()).unwrap_or(0) as u32;");
            }
            Kind::Slider => {
                let _ = writeln!(s, "    d.{n} = rec.get({i}).as_i64().unwrap_or(d.{n});");
            }
            // Пустая дата не трогает поле даты (там сегодняшняя).
            Kind::DatePicker => {
                let _ = writeln!(s, "    if !rec.get({i}).to_text().is_empty() {{\n        d.{n} = rec.get({i}).to_text();\n    }}");
            }
            _ => {
                let _ = writeln!(s, "    d.{n} = rec.get({i}).to_text();");
            }
        }
    }
    s.push_str("    loop {\n        if form::run(app, &mut d) != cm::OK {\n            return None;\n        }\n");
    s.push_str("        let values = || -> Result<Vec<Data>, String> {\n            Ok(vec![\n");
    for (i, fd) in t.fields.iter().enumerate() {
        let n = &fd.name;
        let v = match control(fd).map(|c| c.kind) {
            None => format!("rec.get({i}).clone()"),
            Some(Kind::CheckBoxes) => format!("f[{i}].parse(if d.{n} & 1 != 0 {{ \"1\" }} else {{ \"0\" }})?"),
            Some(Kind::RadioButtons) => format!("f[{i}].parse(f[{i}].options().get(d.{n} as usize).map(String::as_str).unwrap_or(\"\"))?"),
            Some(Kind::Slider) => format!("f[{i}].parse(&d.{n}.to_string())?"),
            Some(_) => format!("f[{i}].parse(&d.{n})?"),
        };
        let _ = writeln!(s, "                {v},");
    }
    s.push_str("            ])\n        };\n        match values() {\n");
    s.push_str("            Ok(v) => {\n                let mut r = Record::new(v);\n                r.id = rec.id;\n                return Some(r);\n            }\n");
    s.push_str("            Err(e) => {\n                message_box(app, &e, mf::ERROR | mf::OK_BUTTON);\n            }\n        }\n    }\n}\n\n");
}

/// Общая часть файла: хранение контроллеров, открытие окна, команды, `idle`.
const COMMON: &str = r##"thread_local! {
    /// Открытые окна таблиц: имя таблицы и её контроллер.
    static OPEN: RefCell<Vec<Open>> = const { RefCell::new(Vec::new()) };
}

/// Правка записи формой: схема, запись → новая запись (`None` — отмена).
type EditFn = fn(&mut Program, &Schema, &Record) -> Option<Record>;

/// Открытое окно таблицы.
struct Open {
    name: &'static str,
    crud: CrudController,
    /// Форма правки из дизайнера; `None` — автодиалог.
    edit: Option<EditFn>,
}

/// Каталог данных из аргумента запуска `--data <каталог>`.
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Прочитать аргументы запуска: `--data <каталог>` или `--data=<каталог>` —
/// где искать файлы данных (по умолчанию — текущий каталог).
pub fn init_from_args() {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let dir = match a.strip_prefix("--data=") {
            Some(d) => Some(d.to_string()),
            None if a == "--data" => args.next(),
            None => None,
        };
        if let Some(d) = dir.filter(|d| !d.is_empty()) {
            let _ = DATA_DIR.set(PathBuf::from(d));
            return;
        }
    }
}

/// Полный путь к файлу данных: относительный — от каталога данных.
pub fn data_path(file: &str) -> PathBuf {
    let p = Path::new(file);
    match DATA_DIR.get() {
        Some(dir) if p.is_relative() => dir.join(p),
        _ => p.to_path_buf(),
    }
}

/// Дата в виде ГГГГ-ММ-ДД.
fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| s[r].parse::<u32>().ok();
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else { return false };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d)
}

/// Открыть окно таблицы; уже открытое — сделать текущим.
fn show_table(
    app: &mut Program,
    name: &'static str,
    schema: Schema,
    file: &str,
    caption: &str,
    number: i16,
    edit: Option<EditFn>,
) -> Result<(), String> {
    let open = OPEN.with(|o| o.borrow().iter().find(|t| t.name == name).map(|t| t.crud.window));
    if let Some(win) = open {
        if app.find::<ModelWindow>(win).is_some() {
            app.focus(win);
            return Ok(());
        }
    }
    let path = data_path(file);
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    }
    let model = Model::open(schema, open_storage(&path)?)?.into_ref();
    let r = app.desktop().group.vs.extent();
    let mut c = CrudController::open(app, r, caption, model);
    c.add_title = format!("{caption}: новая запись");
    c.edit_title = caption.to_string();
    if let Some(w) = c.window(app) {
        w.win.number = number;
    }
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        o.retain(|t| t.name != name);
        o.push(Open { name, crud: c, edit });
    });
    Ok(())
}

/// Сообщить об ошибке открытия таблицы.
fn report(app: &mut Program, r: Result<(), String>) {
    if let Err(e) = r {
        message_box(app, &e, mf::ERROR | mf::OK_BUTTON);
    }
}

/// Команды записей (180–182) — контроллеру активного окна таблицы.
/// `false` — активного окна таблицы нет.
pub fn handle_command(app: &mut Program, command: u16) -> bool {
    let mut ev = Event::command_event(command);
    // Контроллеры вынимаются на время обработки: диалог правки модальный,
    // и повторно занять список во время него нельзя.
    let mut list = OPEN.with(|o| std::mem::take(&mut *o.borrow_mut()));
    let done = list.iter_mut().any(|t| match t.edit {
        Some(edit) if command != CM_RECORD_DELETE && t.crud.is_active(app) => {
            form_command(app, &t.crud, edit, command);
            true
        }
        _ => t.crud.handle(app, &mut ev),
    });
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        list.append(&mut o);
        *o = list;
    });
    done
}

/// «Добавить» или «Изменить» формой правки.
fn form_command(app: &mut Program, c: &CrudController, edit: EditFn, command: u16) {
    let schema = c.model.borrow().schema().clone();
    let r = if command == CM_RECORD_ADD {
        let Some(rec) = edit(app, &schema, &schema.new_record()) else { return };
        c.model.borrow_mut().add(rec)
    } else {
        let Some(i) = c.window(app).and_then(|w| w.current()) else { return };
        let rec = c.model.borrow().get(i).cloned();
        let Some(rec) = rec else { return };
        let Some(new) = edit(app, &schema, &rec) else { return };
        c.model.borrow_mut().update(i, new)
    };
    match r {
        Ok(i) => {
            if let Some(w) = c.window(app) {
                w.refresh();
                w.select(i);
            }
        }
        Err(e) => {
            message_box(app, &e, mf::ERROR | mf::OK_BUTTON);
        }
    }
}

/// Из `idle` программы: забыть закрытые окна; разрешить или запретить
/// «Добавить», «Изменить» и «Удалить».
pub fn idle(app: &mut Program) {
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        o.retain(|t| app.find::<ModelWindow>(t.crud.window).is_some());
        if o.is_empty() {
            for c in [CM_RECORD_ADD, CM_RECORD_EDIT, CM_RECORD_DELETE] {
                app.disable_command(c);
            }
        }
        for t in o.iter() {
            t.crud.update_commands(app);
        }
    });
}

/// Модель открытой таблицы по имени (`None` — окно не открыто): для
/// своего кода — прочитать записи, посчитать, выгрузить.
pub fn model(name: &str) -> Option<ModelRef> {
    OPEN.with(|o| o.borrow().iter().find(|t| t.name == name).map(|t| t.crud.model.clone()))
}
"##;

/// Текст `src/ui/data.rs`.
pub fn data_rs(p: &Project, forms: &[Form]) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "{}", GENERATED_MARK);
    let _ = writeln!(s, "//! Таблицы данных программы «{}» — источник: раздел `data` модели `{}.tvsp`.", p.app.title, p.name);
    s.push_str("//!\n//! Файлы данных ищутся от текущего каталога; другой каталог задаётся\n//! аргументом запуска `--data <каталог>`.\n");
    // Правка формой заполняет `ИмяData` по полю — clippy предложил бы
    // один литерал структуры.
    s.push_str("#![allow(dead_code, unused_imports, clippy::field_reassign_with_default)]\n\n");
    s.push_str("use std::cell::RefCell;\nuse std::path::{Path, PathBuf};\nuse std::sync::OnceLock;\n\n");
    s.push_str("use tvision::mvc::*;\nuse tvision::*;\n\npub use tvision::mvc::{CM_RECORD_ADD, CM_RECORD_DELETE, CM_RECORD_EDIT};\n\n");
    s.push_str(COMMON);
    for t in &p.data {
        let _ = writeln!(s, "\n// ---------------------------------------------------------------------");
        let _ = writeln!(s, "// Таблица «{}» ({})", t.title, t.name);
        let _ = writeln!(s, "// ---------------------------------------------------------------------\n");
        let _ = writeln!(s, "/// Схема записи таблицы «{}».", t.title);
        let _ = writeln!(s, "pub fn {}_schema() -> Schema {{", t.name);
        let _ = writeln!(s, "    Schema::new(\n        {},\n        vec![", rust_str(&t.name));
        for f in &t.fields {
            let _ = writeln!(s, "            {},", field_code(t, f));
        }
        s.push_str("        ],\n    )\n}\n\n");
        for f in &t.fields {
            if let Some((fname, body, _)) = check_code(t, f) {
                let _ = writeln!(s, "/// Проверка поля «{}».\nfn {fname}(s: &str) -> bool {{\n    {body}\n}}\n", f.plain_title());
            }
        }
        let form = edit_form(t, forms);
        if let Some(f) = form {
            form_edit_code(t, f, &mut s);
        }
        let _ = writeln!(s, "/// Открыть окно таблицы «{}» (файл `{}`).", t.title, t.file.trim());
        let _ = writeln!(s, "pub fn open_{}(app: &mut Program) {{", t.name);
        let _ = writeln!(
            s,
            "    let r = show_table(app, {}, {}_schema(), {}, {}, {}, {});\n    report(app, r);\n}}",
            rust_str(&t.name),
            t.name,
            rust_str(t.file.trim()),
            rust_str(&t.title),
            t.number,
            if form.is_some() { format!("Some(edit_{})", t.name) } else { "None".into() }
        );
    }
    s
}

/// Включить или выключить признак `sqlite` у зависимости `tvision-rs` в
/// тексте Cargo.toml. `Ok(None)` — менять нечего; `Err` — строку
/// зависимости не удалось разобрать (тогда признак надо добавить руками).
pub fn sqlite_feature(toml: &str, on: bool) -> Result<Option<String>, String> {
    match sqlite_feature_inner(toml, on) {
        // Выключать нечего, если строку не разобрать.
        Err(_) if !on => Ok(None),
        r => r,
    }
}

fn sqlite_feature_inner(toml: &str, on: bool) -> Result<Option<String>, String> {
    let mut lines: Vec<String> = toml.lines().map(str::to_string).collect();
    let Some(i) = lines.iter().position(|l| {
        let t = l.trim_start();
        t.starts_with("tvision-rs") && t["tvision-rs".len()..].trim_start().starts_with('=')
    }) else {
        return Err("в Cargo.toml нет строки зависимости tvision-rs".into());
    };
    let line = lines[i].clone();
    let (head, value) = line.split_once('=').unwrap();
    let value = value.trim();
    // Версия строкой: tvision-rs = "0.1" → { version = "0.1", features = [...] }.
    let table = if value.starts_with('"') {
        if !on {
            return Ok(None);
        }
        format!("{{ version = {value} }}")
    } else if value.starts_with('{') && value.ends_with('}') {
        value.to_string()
    } else {
        return Err(format!("непонятная строка зависимости: {line}"));
    };
    let inner = table[1..table.len() - 1].trim().trim_end_matches(',').trim();
    // Разбор «ключ = значение» верхнего уровня (запятые внутри [] и "" не считаются).
    let mut parts: Vec<String> = Vec::new();
    let (mut depth, mut quoted, mut cur) = (0, false, String::new());
    for ch in inner.chars() {
        match ch {
            '"' => quoted = !quoted,
            '[' if !quoted => depth += 1,
            ']' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                parts.push(cur.trim().to_string());
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    if !cur.trim().is_empty() {
        parts.push(cur.trim().to_string());
    }
    let fpos = parts.iter().position(|p| p.split_once('=').is_some_and(|(k, _)| k.trim() == "features"));
    let mut features: Vec<String> = match fpos {
        Some(k) => {
            let v = parts[k].split_once('=').unwrap().1.trim();
            let v = v.strip_prefix('[').and_then(|v| v.strip_suffix(']')).ok_or_else(|| format!("непонятный список features: {line}"))?;
            v.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
        }
        None => Vec::new(),
    };
    let has = features.iter().any(|f| f.trim_matches('"') == "sqlite");
    if has == on {
        return Ok(None);
    }
    if on {
        features.push("\"sqlite\"".into());
    } else {
        features.retain(|f| f.trim_matches('"') != "sqlite");
    }
    let fpart = format!("features = [{}]", features.join(", "));
    match (fpos, features.is_empty()) {
        (Some(k), true) => {
            parts.remove(k);
        }
        (Some(k), false) => parts[k] = fpart,
        (None, _) => parts.push(fpart),
    }
    lines[i] = format!("{}= {{ {} }}", head, parts.join(", "));
    let mut out = lines.join("\n");
    if toml.ends_with('\n') {
        out.push('\n');
    }
    Ok(Some(out))
}
