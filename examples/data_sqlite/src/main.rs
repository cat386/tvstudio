//! «Библиотека» на таблицах данных TV Studio, хранение — SQLite.
//!
//! Таблицы «Книги» и «Читатели» описаны в модели проекта
//! (`data_sqlite.tvsp`, Проект → Данные) и лежат в одной базе
//! `data/library.db` — каждая в своей таблице SQL (`books`, `readers`).
//! Окна таблиц, правка записей автодиалогом (Ins / Enter / Del), проверки
//! полей и сохранение генерируются в `src/ui/data.rs`. Для файла `.db`
//! студия сама включила признак `sqlite` у tvision-rs в `Cargo.toml`
//! (Windows — системная winsqlite3, Linux — пакет `libsqlite3-dev`).
//!
//! Свой код здесь — образцы записей при первом запуске и отчёт
//! «Отчёты → Книги по жанрам» (Ctrl+G): обычный запрос SQL к той же базе
//! через `tvision::sqlite`.
//!
//! Файлы данных ищутся от текущего каталога; другой каталог —
//! `cargo run -- --data КАТАЛОГ`.

mod forms;
mod ui;

use tvision::mvc::{open_storage, Model, Record, Schema};
use tvision::sqlite::Connection;
use tvision::*;
use ui::cmd;

/// База обеих таблиц (как в модели проекта).
const DB: &str = "data/library.db";

/// Обработчик событий программы.
struct App;

impl AppHandler for App {
    fn handle_event(&mut self, app: &mut Program, ev: &mut Event) {
        let Some(command) = ev.command() else { return };
        // Действия из модели (открыть таблицу, «О программе») и команды
        // записей таблиц данных.
        if ui::handle_command(app, command) {
            ev.clear();
            return;
        }
        if command == cmd::GENRES {
            let text = match genres_report() {
                Ok(t) => t,
                Err(e) => format!("\x03Ошибка запроса:\n\x03{e}"),
            };
            message_box(app, &text, mf::INFORMATION | mf::OK_BUTTON);
            ev.clear();
        }
    }

    /// Между событиями: окна таблиц разрешают и запрещают «Изменить» и
    /// «Удалить».
    fn idle(&mut self, app: &mut Program) {
        ui::idle(app);
    }
}

/// Отчёты → Книги по жанрам: свой запрос к базе таблиц данных. Окно
/// таблицы пишет в базу сразу после правки, поэтому отчёт всегда свежий.
fn genres_report() -> Result<String, String> {
    let db = Connection::open(ui::data::data_path(DB)).map_err(|e| e.to_string())?;
    let rows =
        db.query("SELECT genre, COUNT(*), SUM(available) FROM books GROUP BY genre ORDER BY COUNT(*) DESC, genre", &[]).map_err(|e| e.to_string())?;
    if rows.is_empty() {
        return Ok("\x03Книг пока нет.".into());
    }
    let lines: Vec<String> =
        rows.iter().map(|r| format!("{:<10} {:>3}, на полке {}", r[0].to_text(), r[1].to_text(), r[2].as_i64().unwrap_or(0))).collect();
    Ok(lines.join("\n"))
}

/// Образцы книг: значения полей текстом, как их вводят в диалоге.
const SAMPLE_BOOKS: &[&[&str]] = &[
    &["Капитанская дочка", "А. С. Пушкин", "1836", "роман", "1"],
    &["Евгений Онегин", "А. С. Пушкин", "1833", "стихи", "1"],
    &["Шинель", "Н. В. Гоголь", "1842", "повесть", "0"],
    &["Краткая история времени", "С. Хокинг", "1988", "научное", "1"],
    &["Денискины рассказы", "В. Драгунский", "1961", "детское", "1"],
    &["Мастер и Маргарита", "М. А. Булгаков", "1967", "роман", "0"],
];

const SAMPLE_READERS: &[&[&str]] = &[&["Иванова Анна", "495-10-20", "2025-09-01"], &["Петров Сергей", "812-33-44", "2026-02-14"]];

/// Образцы записей — если базы ещё нет (первый запуск).
fn seed() -> Result<(), String> {
    if ui::data::data_path(DB).exists() {
        return Ok(());
    }
    seed_table(ui::data::books_schema(), SAMPLE_BOOKS)?;
    seed_table(ui::data::readers_schema(), SAMPLE_READERS)
}

/// Добавить строки `rows` в таблицу базы (таблица SQL создаётся сама).
fn seed_table(schema: Schema, rows: &[&[&str]]) -> Result<(), String> {
    let path = ui::data::data_path(DB);
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut m = Model::open(schema, open_storage(&path)?)?;
    for row in rows {
        let values = m.schema().fields.iter().zip(row.iter()).map(|(f, v)| f.parse(v)).collect::<Result<Vec<_>, _>>()?;
        m.add(Record::new(values))?;
    }
    Ok(())
}

fn main() -> std::io::Result<()> {
    ui::setup();
    let mut app = Program::with_terminal(Some(ui::menu_bar()), Some(ui::status_line()))?;
    ui::startup(&mut app);
    if let Err(e) = seed() {
        message_box(&mut app, &e, mf::ERROR | mf::OK_BUTTON);
    }
    ui::data::open_books(&mut app);
    app.run(&mut App);
    Ok(())
}

#[cfg(test)]
mod tests;
