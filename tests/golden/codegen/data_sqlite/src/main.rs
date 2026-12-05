//! Программа «Библиотека (SQLite)».
//!
//! Каркас создан TV Studio. Этот файл ваш: здесь пишется поведение
//! программы. Меню, строка состояния, команды и формы описаны в модели
//! проекта (data_sqlite.tvsp) и генерируются в `ui.rs` и `forms/` при каждой
//! сборке — их руками не правят.

mod forms;
mod ui;

use tvision::*;

/// Обработчик событий программы (то, что в C++ было `TApplication::handleEvent`).
struct App;

impl AppHandler for App {
    fn handle_event(&mut self, app: &mut Program, ev: &mut Event) {
        let Some(command) = ev.command() else { return };
        // Действия, заданные в модели: открыть форму, показать сообщение.
        if ui::handle_command(app, command) {
            ev.clear();
            return;
        }
        // Свои команды обрабатывайте здесь, например:
        // if command == ui::cmd::MY_COMMAND {
        //     message_box(app, "Привет!", mf::INFORMATION | mf::OK_BUTTON);
        //     ev.clear();
        // }
    }

    /// Между событиями: запрет и разрешение команд (окна таблиц данных).
    fn idle(&mut self, app: &mut Program) {
        ui::idle(app);
    }
}

fn main() -> std::io::Result<()> {
    ui::setup();
    let mut app = Program::with_terminal(Some(ui::menu_bar()), Some(ui::status_line()))?;
    ui::startup(&mut app);
    app.run(&mut App);
    Ok(())
}
