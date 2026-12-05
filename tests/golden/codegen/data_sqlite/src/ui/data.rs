// Сгенерировано TV Studio. Не редактируйте: файл перезаписывается.
// @tvstudio-digest: 07e0423e465f643d
//! Таблицы данных программы «Библиотека (SQLite)» — источник: раздел `data` модели `data_sqlite.tvsp`.
//!
//! Файлы данных ищутся от текущего каталога; другой каталог задаётся
//! аргументом запуска `--data <каталог>`.
#![allow(dead_code, unused_imports, clippy::field_reassign_with_default)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use tvision::mvc::*;
use tvision::*;

pub use tvision::mvc::{CM_RECORD_ADD, CM_RECORD_DELETE, CM_RECORD_EDIT};

thread_local! {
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

// ---------------------------------------------------------------------
// Таблица «Книги» (books)
// ---------------------------------------------------------------------

/// Схема записи таблицы «Книги».
pub fn books_schema() -> Schema {
    Schema::new(
        "books",
        vec![
            Field::text("title", "~Н~азвание").required().width(30).max_len(100),
            Field::text("author", "~А~втор").width(20).max_len(60),
            Field::int("year", "~Г~од").width(6).check(check_books_year, "В поле «Год» нужно число от 1450 до 2100."),
            Field::choice("genre", "~Ж~анр", &["роман", "повесть", "стихи", "научное", "детское"]).width(9),
            Field::bool("available", "На ~п~олке"),
        ],
    )
}

/// Проверка поля «Год».
fn check_books_year(s: &str) -> bool {
    RangeValidator::new(1450, 2100).is_valid(s)
}

/// Открыть окно таблицы «Книги» (файл `data/library.db`).
pub fn open_books(app: &mut Program) {
    let r = show_table(app, "books", books_schema(), "data/library.db", "Книги", 1, None);
    report(app, r);
}

// ---------------------------------------------------------------------
// Таблица «Читатели» (readers)
// ---------------------------------------------------------------------

/// Схема записи таблицы «Читатели».
pub fn readers_schema() -> Schema {
    Schema::new(
        "readers",
        vec![
            Field::text("name", "~Ф~амилия, имя").required().width(26),
            Field::text("phone", "~Т~елефон").width(12).check(check_readers_phone, "Поле «Телефон» заполняется по образцу ###-##-##."),
            Field::text("since", "~З~аписан").width(10).max_len(10).check(check_readers_since, "В поле «Записан» нужна дата в виде ГГГГ-ММ-ДД."),
        ],
    )
}

/// Проверка поля «Телефон».
fn check_readers_phone(s: &str) -> bool {
    PictureValidator::new("###-##-##", false).is_valid(s)
}

/// Проверка поля «Записан».
fn check_readers_since(s: &str) -> bool {
    is_date(s)
}

/// Открыть окно таблицы «Читатели» (файл `data/library.db`).
pub fn open_readers(app: &mut Program) {
    let r = show_table(app, "readers", readers_schema(), "data/library.db", "Читатели", 2, None);
    report(app, r);
}
