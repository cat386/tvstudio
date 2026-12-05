//! Каркас программы: команды, действия, меню и строка состояния
//! ([`AppModel`]).

use crate::json::Json;

/// Стандартные команды tvision-rs: имя в коде, номер, описание.
pub const BUILTIN_COMMANDS: &[(&str, u16, &str)] = &[
    ("cm::QUIT", 1, "выход из программы"),
    ("cm::MENU", 3, "открыть строку меню"),
    ("cm::CLOSE", 4, "закрыть окно"),
    ("cm::ZOOM", 5, "распахнуть окно"),
    ("cm::RESIZE", 6, "размер/перемещение окна"),
    ("cm::NEXT", 7, "следующее окно"),
    ("cm::PREV", 8, "предыдущее окно"),
    ("cm::HELP", 9, "справка"),
    ("cm::OK", 10, "OK (закрывает диалог)"),
    ("cm::CANCEL", 11, "Отмена (закрывает диалог)"),
    ("cm::YES", 12, "Да (закрывает диалог)"),
    ("cm::NO", 13, "Нет (закрывает диалог)"),
    ("cm::CUT", 20, "вырезать"),
    ("cm::COPY", 21, "копировать"),
    ("cm::PASTE", 22, "вставить"),
    ("cm::UNDO", 23, "отменить"),
    ("cm::CLEAR", 24, "удалить выделенное"),
    ("cm::TILE", 25, "окна мозаикой"),
    ("cm::CASCADE", 26, "окна каскадом"),
    ("cm::REDO", 27, "повторить"),
    ("cm::DEFAULT", 14, "кнопка по умолчанию"),
    ("cm::NEW", 30, "новый"),
    ("cm::OPEN", 31, "открыть"),
    ("cm::SAVE", 32, "сохранить"),
    ("cm::SAVE_AS", 33, "сохранить как"),
    ("cm::SAVE_ALL", 34, "сохранить всё"),
    ("cm::CH_DIR", 35, "сменить каталог"),
    ("cm::DOS_SHELL", 36, "оболочка ОС"),
    ("cm::CLOSE_ALL", 37, "закрыть все окна"),
    ("cm::FIND", 82, "найти"),
    ("cm::REPLACE", 83, "заменить"),
    ("cm::SEARCH_AGAIN", 84, "искать дальше"),
    ("cm::SELECT_ALL", 524, "выделить всё"),
    // Записи таблиц данных (`tvision::mvc`): действуют в активном окне таблицы.
    ("mvc::CM_RECORD_ADD", 180, "таблица: добавить запись"),
    ("mvc::CM_RECORD_EDIT", 181, "таблица: изменить запись"),
    ("mvc::CM_RECORD_DELETE", 182, "таблица: удалить запись"),
];

/// Действие, которое выполняет команда (в сгенерированном `ui::handle_command`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Ничего: команду обрабатывает ваш код в `main.rs`.
    None,
    /// Открыть форму (модальный диалог).
    Form(String),
    /// Показать сообщение.
    Message(String),
    /// Открыть окно таблицы данных.
    Table(String),
}

impl Action {
    pub fn to_str(&self) -> String {
        match self {
            Action::None => String::new(),
            Action::Form(f) => format!("form:{}", f),
            Action::Message(m) => format!("message:{}", m),
            Action::Table(t) => format!("table:{}", t),
        }
    }
    pub fn parse(s: &str) -> Action {
        let s = s.trim();
        if let Some(f) = s.strip_prefix("form:") {
            Action::Form(f.trim().to_string())
        } else if let Some(t) = s.strip_prefix("table:") {
            Action::Table(t.trim().to_string())
        } else if let Some(m) = s.strip_prefix("message:") {
            Action::Message(m.to_string())
        } else if s.is_empty() {
            Action::None
        } else {
            Action::Message(s.to_string())
        }
    }
    pub fn describe(&self) -> String {
        match self {
            Action::None => "— (ваш код)".into(),
            Action::Form(f) => format!("открыть форму {}", f),
            Action::Message(m) => format!("сообщение «{}»", m),
            Action::Table(t) => format!("открыть таблицу {}", t),
        }
    }
}

/// Своя команда программы.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandDef {
    /// Имя константы (`ABOUT` → `cmd::ABOUT`).
    pub name: String,
    pub value: u16,
    pub action: Action,
    /// Комментарий к константе.
    pub comment: String,
}

/// Пункт меню.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuNode {
    Item {
        title: String,
        command: String,
        key: String,
        help: i64,
    },
    /// Подменю; `key` — клавиша, раскрывающая его (как Alt+Пробел у «≡»),
    /// `help` — контекст справки.
    Sub {
        title: String,
        key: String,
        help: i64,
        children: Vec<MenuNode>,
    },
    Separator,
}

impl MenuNode {
    pub fn to_json(&self) -> Json {
        match self {
            MenuNode::Item { title, command, key, help } => {
                Json::obj(vec![("title", Json::s(title)), ("command", Json::s(command)), ("key", Json::s(key)), ("help", Json::i(*help))])
            }
            MenuNode::Sub { title, key, help, children } => {
                let mut v = vec![("title", Json::s(title))];
                if !key.is_empty() {
                    v.push(("key", Json::s(key)));
                }
                if *help != 0 {
                    v.push(("help", Json::i(*help)));
                }
                v.push(("items", Json::Arr(children.iter().map(|c| c.to_json()).collect())));
                Json::obj(v)
            }
            MenuNode::Separator => Json::obj(vec![("separator", Json::Bool(true))]),
        }
    }
    pub fn from_json(j: &Json) -> MenuNode {
        if j.bool("separator", false) {
            MenuNode::Separator
        } else if j.get("items").is_some() {
            MenuNode::Sub {
                title: j.str("title"),
                key: j.str("key"),
                help: j.int("help", 0),
                children: j.arr("items").iter().map(MenuNode::from_json).collect(),
            }
        } else {
            MenuNode::Item { title: j.str("title"), command: j.str("command"), key: j.str("key"), help: j.int("help", 0) }
        }
    }
}

/// Элемент строки состояния. Пустой текст — «скрытая» клавиша.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusEntry {
    pub text: String,
    pub key: String,
    pub command: String,
}

/// Каркас программы: меню, строка состояния, команды.
#[derive(Clone, Debug, PartialEq)]
pub struct AppModel {
    /// Заголовок программы (для окна «О программе» и комментариев).
    pub title: String,
    pub menu: Vec<MenuNode>,
    pub status: Vec<StatusEntry>,
    pub commands: Vec<CommandDef>,
    /// Русские надписи стандартных диалогов tvision-rs.
    pub russian: bool,
    /// Форма, которая открывается при запуске программы (пусто — нет).
    pub startup_form: String,
}

impl AppModel {
    /// Модель новой программы: меню «Файл» и «Окно», строка состояния,
    /// команда ABOUT открывает форму `about`.
    pub fn starter(title: &str) -> Self {
        let item = |t: &str, c: &str, k: &str| MenuNode::Item { title: t.into(), command: c.into(), key: k.into(), help: 0 };
        AppModel {
            title: title.into(),
            menu: vec![
                MenuNode::Sub {
                    title: "~Ф~айл".into(),
                    key: String::new(),
                    help: 0,
                    children: vec![item("~О~ программе...", "ABOUT", ""), MenuNode::Separator, item("~В~ыход", "cm::QUIT", "Alt+X")],
                },
                MenuNode::Sub {
                    title: "~О~кно".into(),
                    key: String::new(),
                    help: 0,
                    children: vec![
                        item("~С~ледующее", "cm::NEXT", "F6"),
                        item("Р~а~спахнуть", "cm::ZOOM", "F5"),
                        item("~З~акрыть", "cm::CLOSE", "Alt+F3"),
                    ],
                },
            ],
            status: vec![
                StatusEntry { text: "~Alt+X~ Выход".into(), key: "Alt+X".into(), command: "cm::QUIT".into() },
                StatusEntry { text: "~F10~ Меню".into(), key: "F10".into(), command: "cm::MENU".into() },
                StatusEntry { text: String::new(), key: "Alt+F3".into(), command: "cm::CLOSE".into() },
                StatusEntry { text: String::new(), key: "F6".into(), command: "cm::NEXT".into() },
                StatusEntry { text: String::new(), key: "F5".into(), command: "cm::ZOOM".into() },
            ],
            commands: vec![CommandDef {
                name: "ABOUT".into(),
                value: 100,
                action: Action::Form("about".into()),
                comment: "окно «О программе»".into(),
            }],
            russian: true,
            startup_form: String::new(),
        }
    }

    /// Номер команды по имени (`cm::OK`, `ABOUT`, `cmd::ABOUT` или число).
    pub fn command_value(&self, name: &str) -> Option<u16> {
        let n = name.trim();
        if let Ok(v) = n.parse::<u16>() {
            return Some(v);
        }
        if let Some(&(_, v, _)) = BUILTIN_COMMANDS.iter().find(|(c, _, _)| *c == n) {
            return Some(v);
        }
        let n = n.strip_prefix("cmd::").unwrap_or(n);
        self.commands.iter().find(|c| c.name == n).map(|c| c.value)
    }

    /// Выражение Rust для команды: `cm::OK`, `cmd::ABOUT` или число.
    pub fn command_expr(&self, name: &str) -> String {
        let n = name.trim();
        if n.is_empty() {
            return "0".into();
        }
        if BUILTIN_COMMANDS.iter().any(|(c, _, _)| *c == n) || n.parse::<u16>().is_ok() {
            return n.to_string();
        }
        let n = n.strip_prefix("cmd::").unwrap_or(n);
        if self.commands.iter().any(|c| c.name == n) {
            format!("cmd::{}", n)
        } else {
            // Неизвестная команда — пусть компилятор подскажет.
            format!("cmd::{}", n)
        }
    }

    /// Свободный номер для новой команды (100..=255 можно запрещать).
    pub fn next_command_value(&self) -> u16 {
        (100..=255)
            .chain(1000..u16::MAX)
            .find(|v| !self.commands.iter().any(|c| c.value == *v) && !BUILTIN_COMMANDS.iter().any(|(_, b, _)| b == v))
            .unwrap_or(1000)
    }

    /// Все имена команд (стандартные и свои) — для подсказок.
    pub fn all_command_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.commands.iter().map(|c| c.name.clone()).collect();
        v.extend(BUILTIN_COMMANDS.iter().map(|(n, _, _)| n.to_string()));
        v
    }

    pub fn to_json(&self) -> Json {
        Json::obj(vec![
            ("title", Json::s(&self.title)),
            ("russian", Json::Bool(self.russian)),
            ("startup_form", Json::s(&self.startup_form)),
            ("menu", Json::Arr(self.menu.iter().map(|m| m.to_json()).collect())),
            (
                "status",
                Json::Arr(
                    self.status
                        .iter()
                        .map(|s| Json::obj(vec![("text", Json::s(&s.text)), ("key", Json::s(&s.key)), ("command", Json::s(&s.command))]))
                        .collect(),
                ),
            ),
            (
                "commands",
                Json::Arr(
                    self.commands
                        .iter()
                        .map(|c| {
                            Json::obj(vec![
                                ("name", Json::s(&c.name)),
                                ("value", Json::i(c.value as i64)),
                                ("action", Json::s(&c.action.to_str())),
                                ("comment", Json::s(&c.comment)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }

    pub fn from_json(j: &Json) -> Self {
        AppModel {
            title: j.str("title"),
            russian: j.bool("russian", true),
            startup_form: j.str("startup_form"),
            menu: j.arr("menu").iter().map(MenuNode::from_json).collect(),
            status: j.arr("status").iter().map(|s| StatusEntry { text: s.str("text"), key: s.str("key"), command: s.str("command") }).collect(),
            commands: j
                .arr("commands")
                .iter()
                .map(|c| CommandDef {
                    name: c.str("name"),
                    value: c.int("value", 100) as u16,
                    action: Action::parse(&c.str("action")),
                    comment: c.str("comment"),
                })
                .collect(),
        }
    }
}
