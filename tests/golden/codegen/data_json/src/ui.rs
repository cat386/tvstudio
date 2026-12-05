// Сгенерировано TV Studio. Не редактируйте: файл перезаписывается.
// @tvstudio-digest: 61dc4bc2e80c88f9
//! Каркас программы «Склад (JSON)»: команды, меню, строка состояния, действия.
//! Источник — модель проекта `data_json.tvsp` (Проект → Модель приложения).
#![allow(dead_code, unused_imports, unused_variables)]

use tvision::*;

/// Таблицы данных (`ui/data.rs`).
pub mod data;

/// Свои команды программы. Номера 100..=255 можно запрещать
/// (`app.disable_command`), остальные разрешены всегда.
pub mod cmd {
    /// окно «О программе»
    pub const ABOUT: u16 = 100;
    /// окно таблицы «Товары»
    pub const GOODS: u16 = 101;
    /// окно таблицы «Поставщики»
    pub const SUPPLIERS: u16 = 102;
    /// итоги по товарам (свой код)
    pub const TOTALS: u16 = 103;
}

/// Строка меню.
pub fn menu_bar() -> Menu {
    Menu::new()
        .submenu(
            "~Ф~айл",
            Menu::new()
                .item("~О~ программе...", cmd::ABOUT)
                .separator()
                .item_key("~В~ыход", cm::QUIT, KeyEvent::new(Key::Char('X'), Mods::ALT), "Alt+X"),
        )
        .submenu(
            "~С~правочники",
            Menu::new()
                .item_key("~Т~овары", cmd::GOODS, KeyEvent::new(Key::F(3), Mods::NONE), "F3")
                .item_key("~П~оставщики", cmd::SUPPLIERS, KeyEvent::new(Key::F(4), Mods::NONE), "F4"),
        )
        .submenu(
            "С~е~рвис",
            Menu::new()
                .item_key("~И~тоги...", cmd::TOTALS, KeyEvent::new(Key::Char('T'), Mods::CTRL), "Ctrl+T"),
        )
        .submenu(
            "~О~кно",
            Menu::new()
                .item_key("~С~ледующее", cm::NEXT, KeyEvent::new(Key::F(6), Mods::NONE), "F6")
                .item_key("Р~а~спахнуть", cm::ZOOM, KeyEvent::new(Key::F(5), Mods::NONE), "F5")
                .item_key("~З~акрыть", cm::CLOSE, KeyEvent::new(Key::F(3), Mods::ALT), "Alt+F3"),
        )
}

/// Строка состояния.
pub fn status_line() -> Vec<StatusDef> {
    vec![StatusDef::all(vec![
        StatusItem::new("~Alt+X~ Выход", KeyEvent::new(Key::Char('X'), Mods::ALT), cm::QUIT),
        StatusItem::new("", KeyEvent::new(Key::Char('T'), Mods::CTRL), cmd::TOTALS),
        StatusItem::new("", KeyEvent::new(Key::F(4), Mods::NONE), cmd::SUPPLIERS),
        StatusItem::new("~F3~ Товары", KeyEvent::new(Key::F(3), Mods::NONE), cmd::GOODS),
        StatusItem::new("~F10~ Меню", KeyEvent::new(Key::F(10), Mods::NONE), cm::MENU),
        StatusItem::new("", KeyEvent::new(Key::F(3), Mods::ALT), cm::CLOSE),
        StatusItem::new("", KeyEvent::new(Key::F(6), Mods::NONE), cm::NEXT),
        StatusItem::new("", KeyEvent::new(Key::F(5), Mods::NONE), cm::ZOOM),
        StatusItem::new("~Ins~ Добавить", KeyEvent::new(Key::Ins, Mods::NONE), mvc::CM_RECORD_ADD),
        StatusItem { text: "~Enter~ Изменить".into(), key: None, command: mvc::CM_RECORD_EDIT },
        StatusItem::new("~Del~ Удалить", KeyEvent::new(Key::Del, Mods::NONE), mvc::CM_RECORD_DELETE),
    ])]
}

/// Действия команд из модели. Возвращает `true`, если команда обработана.
pub fn handle_command(app: &mut Program, command: u16) -> bool {
    match command {
        cmd::ABOUT => {
            let mut data = crate::forms::about::AboutData::default();
            crate::forms::about::run(app, &mut data);
            true
        }
        cmd::GOODS => {
            data::open_goods(app);
            true
        }
        cmd::SUPPLIERS => {
            data::open_suppliers(app);
            true
        }
        // Добавить / изменить / удалить запись — окну таблицы.
        mvc::CM_RECORD_ADD | mvc::CM_RECORD_EDIT | mvc::CM_RECORD_DELETE => data::handle_command(app, command),
        _ => false,
    }
}

/// Между событиями (`AppHandler::idle`): запрет и разрешение команд.
pub fn idle(app: &mut Program) {
    data::idle(app);
}

/// Настройка до создания программы.
pub fn setup() {
    // Русские надписи стандартных диалогов (Да/Нет/Отмена, файлы...).
    locale::set_language(locale::Language::Ru);
    // Каталог файлов данных: аргумент запуска --data <каталог>.
    data::init_from_args();
}

/// Действия сразу после запуска (стартовая форма).
pub fn startup(app: &mut Program) {
    let _ = app;
}
