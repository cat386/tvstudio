//! «Склад» на таблицах данных TV Studio, хранение — JSON.
//!
//! Таблицы «Товары» и «Поставщики» описаны в модели проекта
//! (`data_json.tvsp`, Проект → Данные). Окна таблиц, правка записей
//! (Ins / Enter / Del), проверки полей и сохранение в
//! `data/goods.json` и `data/suppliers.json` генерируются в
//! `src/ui/data.rs`. Товары правятся формой `goods_edit` (её сделала
//! кнопка «Создать форму»), поставщики — автодиалогом по полям.
//!
//! Свой код здесь — только образцы записей при первом запуске и
//! «Сервис → Итоги» (Ctrl+T): расчёт по записям `ui::data::model("goods")`.
//!
//! Файлы данных ищутся от текущего каталога; другой каталог —
//! `cargo run -- --data КАТАЛОГ`.

mod forms;
mod ui;

use tvision::mvc::{open_storage, Model, Record, Schema};
use tvision::*;
use ui::cmd;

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
        if command == cmd::TOTALS {
            totals(app);
            ev.clear();
        }
    }

    /// Между событиями: окна таблиц разрешают и запрещают «Изменить» и
    /// «Удалить».
    fn idle(&mut self, app: &mut Program) {
        ui::idle(app);
    }
}

/// Сервис → Итоги: сводка по записям открытой таблицы «Товары».
fn totals(app: &mut Program) {
    let Some(model) = ui::data::model("goods") else {
        message_box(app, "\x03Откройте «Товары» (F3).", mf::INFORMATION | mf::OK_BUTTON);
        return;
    };
    let text = summary(&model.borrow());
    message_box(app, &text, mf::INFORMATION | mf::OK_BUTTON);
}

/// Число товаров, штук и сумма (кол-во × цена).
fn summary(m: &Model) -> String {
    let s = m.schema();
    let (qty, price, order) = (s.index_of("qty").unwrap(), s.index_of("price").unwrap(), s.index_of("order").unwrap());
    let mut pieces = 0;
    let mut sum = 0.0;
    let mut ordered = 0;
    for r in m.records() {
        let q = r.get(qty).as_i64().unwrap_or(0);
        pieces += q;
        sum += q as f64 * r.get(price).as_f64().unwrap_or(0.0);
        ordered += usize::from(r.get(order).as_bool());
    }
    format!("\x03Товаров: {}, под заказ: {ordered}\n\x03Всего штук: {pieces}\n\x03На сумму: {sum:.2}", m.len())
}

/// Образцы товаров: значения полей текстом, как их вводят в диалоге.
const SAMPLE_GOODS: &[&[&str]] = &[
    &["Чайник электрический", "123-4567", "12", "2490", "шт", "0"],
    &["Ноутбук 15\"", "210-0042", "3", "64990", "шт", "1"],
    &["Средство для посуды", "305-1180", "40", "189.5", "л", "0"],
    &["Сахар", "410-0007", "120", "95", "кг", "0"],
    &["Тетрадь 48 л.", "502-3301", "250", "59", "шт", "0"],
];

const SAMPLE_SUPPLIERS: &[&[&str]] =
    &[&["ООО «Чайный дом»", "495-12-34", "Москва", "2025-03-01"], &["ИП Сахаров", "812-55-10", "Тверь", "2026-01-15"]];

/// Образцы записей — если файлов данных ещё нет (первый запуск).
fn seed() -> Result<(), String> {
    seed_table(ui::data::goods_schema(), "data/goods.json", SAMPLE_GOODS)?;
    seed_table(ui::data::suppliers_schema(), "data/suppliers.json", SAMPLE_SUPPLIERS)
}

/// Записать строки `rows` в новый файл таблицы. Путь — как у окна таблицы, с учётом
/// `--data`.
fn seed_table(schema: Schema, file: &str, rows: &[&[&str]]) -> Result<(), String> {
    let path = ui::data::data_path(file);
    if path.exists() {
        return Ok(());
    }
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
    ui::data::open_goods(&mut app);
    app.run(&mut App);
    Ok(())
}

#[cfg(test)]
mod tests;
