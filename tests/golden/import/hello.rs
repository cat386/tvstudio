//! Порт классического примера `hello.cpp` из Turbo Vision.
//!
//! Запуск: `cargo run --example hello`
//! Меню «Hello» → «Greeting...» (или Alt+G) открывает диалог;
//! Alt+X — выход.

use tvision::*;

// Меню, строка состояния и команды — из модели проекта (ui.rs генерирует TV Studio).
mod ui;
#[allow(unused_imports)]
use ui::cmd::*;


/// Аналог класса `THelloApp`: обрабатывает команды, которые не обработали окна.
struct HelloApp;

impl HelloApp {
    /// Аналог `THelloApp::greetingBox()`.
    fn greeting_box(&self, app: &mut Program) {
        let mut d = Dialog::new(Rect::new(25, 5, 55, 16), "Hello, World!");
        d.add(StaticText::new(Rect::new(3, 5, 15, 6), "How are you?"));
        d.add(Button::new(Rect::new(16, 2, 28, 4), "Terrific", cm::CANCEL, bf::NORMAL));
        d.add(Button::new(Rect::new(16, 4, 28, 6), "Ok", cm::CANCEL, bf::NORMAL));
        d.add(Button::new(Rect::new(16, 6, 28, 8), "Lousy", cm::CANCEL, bf::NORMAL));
        d.add(Button::new(Rect::new(16, 8, 28, 10), "Cancel", cm::CANCEL, bf::NORMAL));
        // `deskTop->execView(d)` — модальный запуск диалога.
        app.exec_dialog(d);
    }
}

impl AppHandler for HelloApp {
    /// Аналог `THelloApp::handleEvent`.
    fn handle_event(&mut self, app: &mut Program, ev: &mut Event) {
        if ev.command() == Some(GREET_THEM_CMD) {
            self.greeting_box(app);
            ev.clear();
        }
    }
}

fn main() -> std::io::Result<()> {
    // Аналог `initMenuBar`.
    let menu = ui::menu_bar();
    // Аналог `initStatusLine`.
    let status = ui::status_line();

    let mut app = Program::with_terminal(Some(menu), Some(status))?;
    app.run(&mut HelloApp);
    Ok(())
}
