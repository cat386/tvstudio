//! Таблицы данных программы («Мастер данных», docs/plan-data-wizard.md).
//!
//! Таблица — описание записей (поля и их вид), файл хранения (JSON или
//! SQLite) и окно со списком. По ней генератор пишет код на модуле
//! `tvision::mvc`: схему, окно таблицы и правку записей.

use crate::json::Json;

use super::{is_ident, Action, AppModel, CommandDef, Control, Form, FormClass, Kind, MenuNode, StatusEntry};

/// Вид поля записи.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataKind {
    /// Строка.
    Text,
    /// Целое число.
    Int,
    /// Дробное число.
    Real,
    /// Да / нет.
    Bool,
    /// Один из вариантов (хранится текст варианта).
    Choice(Vec<String>),
    /// Дата ГГГГ-ММ-ДД (хранится строкой).
    Date,
}

impl DataKind {
    /// Все виды по порядку (для списков выбора).
    pub const TAGS: [&'static str; 6] = ["text", "int", "real", "bool", "choice", "date"];

    pub fn tag(&self) -> &'static str {
        match self {
            DataKind::Text => "text",
            DataKind::Int => "int",
            DataKind::Real => "real",
            DataKind::Bool => "bool",
            DataKind::Choice(_) => "choice",
            DataKind::Date => "date",
        }
    }

    /// Вид по метке; неизвестная метка — строка.
    pub fn from_tag(tag: &str, options: Vec<String>) -> DataKind {
        match tag.trim() {
            "int" => DataKind::Int,
            "real" => DataKind::Real,
            "bool" => DataKind::Bool,
            "choice" => DataKind::Choice(options),
            "date" => DataKind::Date,
            _ => DataKind::Text,
        }
    }

    /// Название для людей.
    pub fn title(&self) -> &'static str {
        match self {
            DataKind::Text => "строка",
            DataKind::Int => "целое",
            DataKind::Real => "дробное",
            DataKind::Bool => "да/нет",
            DataKind::Choice(_) => "вариант",
            DataKind::Date => "дата",
        }
    }
}

/// Поле записи.
#[derive(Clone, Debug, PartialEq)]
pub struct DataField {
    /// Имя: ключ JSON, столбец SQLite, поле в коде.
    pub name: String,
    /// Подпись в диалоге и заголовок столбца; `~X~` — горячая буква.
    pub title: String,
    pub kind: DataKind,
    /// Нельзя оставить пустым.
    pub required: bool,
    /// Ширина столбца; 0 — по подписи и виду.
    pub width: i32,
    /// Наибольшая длина строки ввода; 0 — по умолчанию.
    pub max_len: i64,
    /// Проверка ввода, как у строки ввода: `picture:`, `range:`, `filter:`, `lookup:`.
    pub check: String,
}

impl DataField {
    pub fn new(name: &str, title: &str, kind: DataKind) -> Self {
        DataField { name: name.into(), title: title.into(), kind, required: false, width: 0, max_len: 0, check: String::new() }
    }

    /// Подпись без тильд.
    pub fn plain_title(&self) -> String {
        self.title.replace('~', "")
    }

    /// Ширина столбца: заданная или не меньше подписи и типичного значения.
    pub fn column_width(&self) -> i32 {
        if self.width > 0 {
            return self.width;
        }
        let value = match &self.kind {
            DataKind::Text => 16,
            DataKind::Int => 8,
            DataKind::Real => 10,
            DataKind::Bool => 3,
            DataKind::Choice(o) => o.iter().map(|s| s.chars().count()).max().unwrap_or(4) as i32,
            DataKind::Date => 10,
        };
        value.max(self.plain_title().chars().count() as i32)
    }

    pub fn to_json(&self) -> Json {
        let mut v = vec![("name", Json::s(&self.name)), ("title", Json::s(&self.title)), ("kind", Json::s(self.kind.tag()))];
        if let DataKind::Choice(o) = &self.kind {
            v.push(("options", Json::from_strings(o)));
        }
        if self.required {
            v.push(("required", Json::Bool(true)));
        }
        if self.width > 0 {
            v.push(("width", Json::i(self.width as i64)));
        }
        if self.max_len > 0 {
            v.push(("max_len", Json::i(self.max_len)));
        }
        if !self.check.is_empty() {
            v.push(("check", Json::s(&self.check)));
        }
        Json::obj(v)
    }

    pub fn from_json(j: &Json) -> Self {
        DataField {
            name: j.str("name"),
            title: j.str("title"),
            kind: DataKind::from_tag(&j.str("kind"), j.strings("options")),
            required: j.bool("required", false),
            width: j.int("width", 0).clamp(0, 200) as i32,
            max_len: j.int("max_len", 0).clamp(0, 4096),
            check: j.str("check"),
        }
    }
}

/// Чем правится запись.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum DataEditor {
    /// Диалог, собранный по полям автоматически.
    #[default]
    Auto,
    /// Форма-диалог из дизайнера.
    Form(String),
}

impl DataEditor {
    pub fn to_str(&self) -> String {
        match self {
            DataEditor::Auto => "auto".into(),
            DataEditor::Form(f) => format!("form:{f}"),
        }
    }

    pub fn parse(s: &str) -> Self {
        match s.trim().strip_prefix("form:") {
            Some(f) if !f.trim().is_empty() => DataEditor::Form(f.trim().to_string()),
            _ => DataEditor::Auto,
        }
    }
}

/// Таблица данных.
#[derive(Clone, Debug, PartialEq)]
pub struct DataTable {
    /// Имя: модуль и функции в коде, таблица SQLite.
    pub name: String,
    /// Заголовок окна.
    pub title: String,
    /// Файл данных (от текущего каталога программы): `.json` или `.db`.
    pub file: String,
    /// Номер окна (Alt+1…9), 0 — без номера.
    pub number: i16,
    pub editor: DataEditor,
    pub fields: Vec<DataField>,
}

/// Расширения файлов SQLite.
const SQLITE_EXT: [&str; 3] = ["db", "sqlite", "sqlite3"];

impl DataTable {
    pub fn new(name: &str, title: &str) -> Self {
        DataTable {
            name: name.into(),
            title: title.into(),
            file: format!("data/{name}.json"),
            number: 0,
            editor: DataEditor::Auto,
            fields: Vec::new(),
        }
    }

    fn ext(&self) -> String {
        std::path::Path::new(self.file.trim()).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
    }

    /// Хранится ли таблица в базе SQLite.
    pub fn is_sqlite(&self) -> bool {
        SQLITE_EXT.contains(&self.ext().as_str())
    }

    pub fn to_json(&self) -> Json {
        let mut v = vec![("name", Json::s(&self.name)), ("title", Json::s(&self.title)), ("file", Json::s(&self.file))];
        if self.number != 0 {
            v.push(("number", Json::i(self.number as i64)));
        }
        if self.editor != DataEditor::Auto {
            v.push(("editor", Json::s(&self.editor.to_str())));
        }
        v.push(("fields", Json::Arr(self.fields.iter().map(DataField::to_json).collect())));
        Json::obj(v)
    }

    pub fn from_json(j: &Json) -> Self {
        DataTable {
            name: j.str("name"),
            title: j.str("title"),
            file: j.str("file"),
            number: j.int("number", 0).clamp(0, 9) as i16,
            editor: DataEditor::parse(&j.str("editor")),
            fields: j.arr("fields").iter().map(DataField::from_json).collect(),
        }
    }

    /// Замечания к таблице (без сравнения с другими таблицами).
    pub fn check(&self, forms: &[Form]) -> Vec<String> {
        let mut out = Vec::new();
        let who = format!("таблица «{}»", self.name);
        if !is_ident(&self.name) {
            out.push(format!("{who}: имя не годится как идентификатор Rust"));
        }
        let ext = self.ext();
        if self.file.trim().is_empty() {
            out.push(format!("{who}: не задан файл данных"));
        } else if ext != "json" && !SQLITE_EXT.contains(&ext.as_str()) {
            out.push(format!("{who}: файл «{}» — нужен .json, .db, .sqlite или .sqlite3", self.file));
        }
        if !(0..=9).contains(&self.number) {
            out.push(format!("{who}: номер окна — от 0 до 9"));
        }
        if let DataEditor::Form(f) = &self.editor {
            match forms.iter().find(|x| &x.name == f) {
                None => out.push(format!("{who}: нет формы правки «{f}»")),
                Some(x) if x.class != FormClass::Dialog => out.push(format!("{who}: форма правки «{f}» должна быть диалогом")),
                Some(x) => out.extend(self.check_form(x)),
            }
        }
        if self.fields.is_empty() {
            out.push(format!("{who}: нет ни одного поля"));
        }
        let mut seen = std::collections::HashSet::new();
        for f in &self.fields {
            let field = format!("{who}, поле «{}»", f.name);
            if !is_ident(&f.name) {
                out.push(format!("{field}: имя не годится как идентификатор Rust"));
            } else if f.name == "id" {
                out.push(format!("{field}: имя id занято ключом записи"));
            }
            if !seen.insert(f.name.clone()) {
                out.push(format!("{field} повторяется"));
            }
            if f.plain_title().trim().is_empty() {
                out.push(format!("{field}: пустая подпись"));
            }
            if let DataKind::Choice(o) = &f.kind {
                if o.iter().all(|s| s.trim().is_empty()) {
                    out.push(format!("{field}: у варианта нет пунктов"));
                }
            }
            if !f.check.trim().is_empty() {
                if let Err(e) = crate::props::check_validator(&f.check) {
                    out.push(format!("{field}: проверка: {e}"));
                }
            }
        }
        out
    }
}

impl AppModel {
    /// Подключить таблицу к каркасу программы: команда «открыть таблицу»
    /// (если её ещё нет), пункт в меню «Справочники» и клавиши записей
    /// Ins / Enter / Del в строке состояния. Возвращает имя команды.
    ///
    /// Команда с именем таблицы заглавными (`GOODS` для `goods`) и
    /// действием «ваш код» не дублируется: она получает действие
    /// «таблица», а её пункты меню остаются.
    pub fn add_table_ui(&mut self, t: &DataTable) -> String {
        let upper = t.name.to_uppercase();
        let own = self.commands.iter().position(|c| c.action == Action::Table(t.name.clone()));
        let free = || self.commands.iter().position(|c| c.name == upper && c.action == Action::None);
        let name = match own.or_else(free) {
            Some(i) => {
                self.commands[i].action = Action::Table(t.name.clone());
                self.commands[i].name.clone()
            }
            None => {
                let base = format!("OPEN_{}", t.name.to_uppercase());
                let mut name = base.clone();
                let mut n = 2;
                while self.commands.iter().any(|c| c.name == name) {
                    name = format!("{base}_{n}");
                    n += 1;
                }
                let value = self.next_command_value();
                self.commands.push(CommandDef {
                    name: name.clone(),
                    value,
                    action: Action::Table(t.name.clone()),
                    comment: format!("таблица «{}»", t.title),
                });
                name
            }
        };
        // Пункт с этой командой уже есть где-либо в меню — второй не нужен.
        fn in_menu(items: &[MenuNode], name: &str) -> bool {
            items.iter().any(|m| match m {
                MenuNode::Item { command, .. } => command == name,
                MenuNode::Sub { children, .. } => in_menu(children, name),
                MenuNode::Separator => false,
            })
        }
        if !in_menu(&self.menu, &name) {
            self.add_table_item(t, &name);
        }
        // Клавиши записей в строке состояния.
        for (text, key, command) in [
            ("~Ins~ Добавить", "Ins", "mvc::CM_RECORD_ADD"),
            ("~Enter~ Изменить", "", "mvc::CM_RECORD_EDIT"),
            ("~Del~ Удалить", "Del", "mvc::CM_RECORD_DELETE"),
        ] {
            let value = self.command_value(command);
            if !self.status.iter().any(|e| self.command_value(&e.command) == value) {
                self.status.push(StatusEntry { text: text.into(), key: key.into(), command: command.into() });
            }
        }
        name
    }

    /// Пункт таблицы в меню «Справочники» (меню создаётся перед «Окном»
    /// или в конце); горячая буква — первая ещё не занятая в подменю.
    fn add_table_item(&mut self, t: &DataTable, name: &str) {
        let plain = |s: &str| s.replace('~', "");
        let pos = self.menu.iter().position(|m| matches!(m, MenuNode::Sub { title, .. } if plain(title) == "Справочники"));
        let pos = pos.unwrap_or_else(|| {
            let at = self.menu.iter().position(|m| matches!(m, MenuNode::Sub { title, .. } if plain(title) == "Окно")).unwrap_or(self.menu.len());
            self.menu.insert(at, MenuNode::Sub { title: "~С~правочники".into(), key: String::new(), help: 0, children: Vec::new() });
            at
        });
        let MenuNode::Sub { children, .. } = &mut self.menu[pos] else { return };
        let used: Vec<char> = children
            .iter()
            .filter_map(|c| match c {
                MenuNode::Item { title, .. } | MenuNode::Sub { title, .. } => hot_letter(title),
                MenuNode::Separator => None,
            })
            .collect();
        let title = t.title.replace('~', "");
        let free = title.char_indices().find(|(_, ch)| ch.is_alphanumeric() && !used.contains(&ch.to_lowercase().next().unwrap_or(*ch)));
        let title = match free {
            Some((i, ch)) => format!("{}~{}~{}", &title[..i], ch, &title[i + ch.len_utf8()..]),
            None => title,
        };
        children.push(MenuNode::Item { title, command: name.to_string(), key: String::new(), help: 0 });
    }
}

/// Горячая буква пункта (`~Т~овары` → `т`).
fn hot_letter(title: &str) -> Option<char> {
    let (_, rest) = title.split_once('~')?;
    rest.chars().next().and_then(|c| c.to_lowercase().next())
}

impl AppModel {
    /// Убрать из каркаса то, что относится к таблице `name`: команды
    /// «открыть таблицу», их пункты меню и элементы строки состояния;
    /// опустевшее меню «Справочники»; клавиши записей — если `last`
    /// (других таблиц не осталось).
    pub fn remove_table_ui(&mut self, name: &str, last: bool) {
        let gone: Vec<String> = self.commands.iter().filter(|c| matches!(&c.action, Action::Table(t) if t == name)).map(|c| c.name.clone()).collect();
        self.commands.retain(|c| !gone.contains(&c.name));
        fn prune(items: &mut Vec<MenuNode>, gone: &[String]) {
            items.retain(|m| !matches!(m, MenuNode::Item { command, .. } if gone.contains(command)));
            for m in items.iter_mut() {
                if let MenuNode::Sub { children, .. } = m {
                    prune(children, gone);
                }
            }
        }
        prune(&mut self.menu, &gone);
        self.menu.retain(|m| !matches!(m, MenuNode::Sub { title, children, .. } if children.is_empty() && title.replace('~', "") == "Справочники"));
        self.status.retain(|e| !gone.contains(&e.command));
        if last {
            let record = ["mvc::CM_RECORD_ADD", "mvc::CM_RECORD_EDIT", "mvc::CM_RECORD_DELETE"];
            self.status.retain(|e| !record.contains(&e.command.as_str()));
        }
    }
}

/// Годится ли элемент формы вида `kind` для поля вида `field`.
pub fn control_fits(field: &DataKind, kind: Kind) -> bool {
    match field {
        DataKind::Text => matches!(kind, Kind::InputLine | Kind::ComboBox | Kind::Memo),
        DataKind::Int => matches!(kind, Kind::InputLine | Kind::ComboBox | Kind::Slider),
        DataKind::Real => matches!(kind, Kind::InputLine | Kind::ComboBox),
        DataKind::Bool => kind == Kind::CheckBoxes,
        DataKind::Choice(_) => matches!(kind, Kind::RadioButtons | Kind::ComboBox | Kind::InputLine),
        DataKind::Date => matches!(kind, Kind::DatePicker | Kind::InputLine),
    }
}

/// Сколько вариантов показывать переключателями (больше — полем со списком).
const RADIO_MAX: usize = 4;

impl DataTable {
    /// Имя формы правки по умолчанию.
    pub fn edit_form_name(&self) -> String {
        format!("{}_edit", self.name)
    }

    /// Форма правки записи: метка и элемент на каждое поле (по виду),
    /// кнопки OK и «Отмена». Имена элементов — имена полей.
    pub fn edit_form(&self) -> Form {
        let mut f = Form::new(&self.edit_form_name(), &format!("{}: запись", self.title.trim()));
        let label_w = self.fields.iter().filter(|x| x.kind != DataKind::Bool).map(|x| x.plain_title().chars().count() as i32).max().unwrap_or(0) + 2;
        let x = 3 + label_w;
        let mut y = 2;
        let mut right = 0;
        for fd in &self.fields {
            let mut c = match &fd.kind {
                DataKind::Bool => {
                    let mut c = Control::new(Kind::CheckBoxes, &fd.name, x, y);
                    c.items = vec![fd.title.clone()];
                    c.w = fd.plain_title().chars().count() as i32 + 6;
                    c.h = 1;
                    c
                }
                DataKind::Choice(o) if o.len() <= RADIO_MAX => {
                    let mut c = Control::new(Kind::RadioButtons, &fd.name, x, y);
                    c.items = o.clone();
                    c.w = o.iter().map(|s| s.chars().count() as i32).max().unwrap_or(4) + 6;
                    c.h = o.len().max(1) as i32;
                    c
                }
                DataKind::Choice(o) => {
                    let mut c = Control::new(Kind::ComboBox, &fd.name, x, y);
                    c.items = o.clone();
                    c.text = o.first().cloned().unwrap_or_default();
                    c.w = o.iter().map(|s| s.chars().count() as i32).max().unwrap_or(4).clamp(8, 40) + 5;
                    c
                }
                DataKind::Date => Control::new(Kind::DatePicker, &fd.name, x, y),
                kind => {
                    let mut c = Control::new(Kind::InputLine, &fd.name, x, y);
                    let len = match kind {
                        DataKind::Int => 20,
                        DataKind::Real => 30,
                        _ => 100,
                    };
                    c.max_len = if fd.max_len > 0 { fd.max_len } else { len };
                    c.w = (fd.column_width() + 2).clamp(8, 40);
                    c.validator = match kind {
                        _ if !fd.check.trim().is_empty() => fd.check.trim().to_string(),
                        DataKind::Int => "filter:-0123456789".into(),
                        DataKind::Real => "filter:-0123456789.,".into(),
                        _ => String::new(),
                    };
                    c
                }
            };
            c.text = match c.kind {
                Kind::ComboBox => c.text,
                _ => String::new(),
            };
            if fd.kind != DataKind::Bool {
                let mut l = Control::new(Kind::Label, &format!("lbl_{}", fd.name), 2, y);
                l.text = fd.title.clone();
                l.w = label_w;
                l.link = fd.name.clone();
                f.controls.push(l);
            }
            right = right.max(c.x + c.w);
            y += c.h;
            f.controls.push(c);
        }
        f.w = (right + 3).max(40);
        let mid = f.w / 2;
        let mut ok = Control::new(Kind::Button, "ok", mid - 13, y + 1);
        ok.default = true;
        let mut cancel = Control::new(Kind::Button, "cancel", mid + 1, y + 1);
        cancel.text = "Отмена".into();
        cancel.command = "cm::CANCEL".into();
        f.controls.push(ok);
        f.controls.push(cancel);
        f.h = y + 4;
        f
    }

    /// Замечания к форме правки: поля таблицы без подходящего элемента,
    /// лишние элементы с данными, нет кнопки OK.
    pub fn check_form(&self, form: &Form) -> Vec<String> {
        let who = format!("таблица «{}», форма «{}»", self.name, form.name);
        let mut out = Vec::new();
        for fd in &self.fields {
            match form.controls.iter().find(|c| c.name == fd.name) {
                None => out.push(format!("{who}: нет элемента для поля «{}»", fd.name)),
                Some(c) if !control_fits(&fd.kind, c.kind) => {
                    out.push(format!("{who}: поле «{}» ({}) нельзя править элементом «{}»", fd.name, fd.kind.title(), c.kind.title()))
                }
                _ => {}
            }
        }
        for c in form.data_controls() {
            if !self.fields.iter().any(|fd| fd.name == c.name) {
                out.push(format!("{who}: элемент «{}» не связан с полем таблицы (его значение не сохраняется)", c.name));
            }
        }
        if !form.controls.iter().any(|c| c.kind == Kind::Button && c.command.trim() == "cm::OK") {
            out.push(format!("{who}: нет кнопки с командой cm::OK"));
        }
        out
    }
}
