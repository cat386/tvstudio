//! Элементы формы: виды ([`Kind`]), свойства ([`Control`]), разбор
//! колонок и пунктов дерева.

use tvision::Rect;

use crate::json::Json;

/// Вид элемента формы.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    StaticText,
    Label,
    Button,
    InputLine,
    CheckBoxes,
    RadioButtons,
    ListBox,
    Memo,
    ComboBox,
    ScrollBar,
    ProgressBar,
    Table,
    TreeView,
    /// Линия (tvision-rs `Line`): соединяется с другими линиями и рамкой.
    Line,
    /// Ползунок (tvision-rs `Slider`): число из диапазона, данные — `i64`.
    Slider,
    /// Поле даты с выпадающим календарём (`DatePicker`), данные — `ГГГГ-ММ-ДД`.
    DatePicker,
}

impl Kind {
    /// Все виды — в порядке палитры компонентов.
    pub const ALL: [Kind; 16] = [
        Kind::StaticText,
        Kind::Label,
        Kind::Button,
        Kind::InputLine,
        Kind::CheckBoxes,
        Kind::RadioButtons,
        Kind::ListBox,
        Kind::Memo,
        Kind::ComboBox,
        Kind::ScrollBar,
        Kind::ProgressBar,
        Kind::Table,
        Kind::TreeView,
        Kind::Line,
        Kind::Slider,
        Kind::DatePicker,
    ];

    /// Имя для файлов формы.
    pub fn id(self) -> &'static str {
        match self {
            Kind::StaticText => "static_text",
            Kind::Label => "label",
            Kind::Button => "button",
            Kind::InputLine => "input_line",
            Kind::CheckBoxes => "check_boxes",
            Kind::RadioButtons => "radio_buttons",
            Kind::ListBox => "list_box",
            Kind::Memo => "memo",
            Kind::ComboBox => "combo_box",
            Kind::ScrollBar => "scroll_bar",
            Kind::ProgressBar => "progress_bar",
            Kind::Table => "table",
            Kind::TreeView => "tree_view",
            Kind::Line => "line",
            Kind::Slider => "slider",
            Kind::DatePicker => "date_picker",
        }
    }

    pub fn from_id(s: &str) -> Option<Kind> {
        Kind::ALL.iter().copied().find(|k| k.id() == s)
    }

    /// Название для пользователя.
    pub fn title(self) -> &'static str {
        match self {
            Kind::StaticText => "Текст",
            Kind::Label => "Метка",
            Kind::Button => "Кнопка",
            Kind::InputLine => "Строка ввода",
            Kind::CheckBoxes => "Флажки",
            Kind::RadioButtons => "Переключатели",
            Kind::ListBox => "Список",
            Kind::Memo => "Многострочное поле",
            Kind::ComboBox => "Поле со списком",
            Kind::ScrollBar => "Полоса прокрутки",
            Kind::ProgressBar => "Полоса выполнения",
            Kind::Table => "Таблица",
            Kind::TreeView => "Дерево",
            Kind::Line => "Линия",
            Kind::Slider => "Ползунок",
            Kind::DatePicker => "Поле даты",
        }
    }

    /// Тип tvision-rs, который соответствует элементу.
    pub fn rust_type(self) -> &'static str {
        match self {
            Kind::StaticText => "StaticText",
            Kind::Label => "Label",
            Kind::Button => "Button",
            Kind::InputLine => "InputLine",
            Kind::CheckBoxes => "CheckBoxes",
            Kind::RadioButtons => "RadioButtons",
            Kind::ListBox => "ListBox",
            Kind::Memo => "Memo",
            Kind::ComboBox => "InputLine + Combo",
            Kind::ScrollBar => "ScrollBar",
            Kind::ProgressBar => "ProgressBar",
            Kind::Table => "Table",
            Kind::TreeView => "TreeView",
            Kind::Line => "Line",
            Kind::Slider => "Slider",
            Kind::DatePicker => "DatePicker",
        }
    }

    /// Начало имени нового элемента.
    pub fn prefix(self) -> &'static str {
        match self {
            Kind::StaticText => "text",
            Kind::Label => "label",
            Kind::Button => "button",
            Kind::InputLine => "input",
            Kind::CheckBoxes => "checks",
            Kind::RadioButtons => "radios",
            Kind::ListBox => "list",
            Kind::Memo => "memo",
            Kind::ComboBox => "combo",
            Kind::ScrollBar => "scroll",
            Kind::ProgressBar => "progress",
            Kind::Table => "table",
            Kind::TreeView => "tree",
            Kind::Line => "line",
            Kind::Slider => "slider",
            Kind::DatePicker => "date",
        }
    }

    /// Размер нового элемента.
    pub fn default_size(self) -> (i32, i32) {
        match self {
            Kind::StaticText => (20, 1),
            Kind::Label => (12, 1),
            Kind::Button => (12, 2),
            Kind::InputLine => (24, 1),
            Kind::CheckBoxes | Kind::RadioButtons => (20, 2),
            Kind::ListBox => (24, 5),
            Kind::Memo => (30, 4),
            Kind::ComboBox => (24, 1),
            Kind::ScrollBar => (1, 6),
            Kind::ProgressBar => (30, 1),
            Kind::Table => (40, 6),
            Kind::TreeView => (30, 8),
            Kind::Line => (20, 1),
            Kind::Slider => (26, 1),
            Kind::DatePicker => (16, 1),
        }
    }

    /// Участвует ли элемент в обмене данными диалога (`get_data`/`set_data`).
    pub fn has_data(self) -> bool {
        matches!(
            self,
            Kind::InputLine
                | Kind::CheckBoxes
                | Kind::RadioButtons
                | Kind::ListBox
                | Kind::Memo
                | Kind::ComboBox
                | Kind::ProgressBar
                | Kind::Table
                | Kind::Slider
                | Kind::DatePicker
        )
    }

    /// Получает ли элемент фокус (участвует в переходе по Tab).
    pub fn selectable(self) -> bool {
        matches!(
            self,
            Kind::Button
                | Kind::InputLine
                | Kind::CheckBoxes
                | Kind::RadioButtons
                | Kind::ListBox
                | Kind::Memo
                | Kind::ComboBox
                | Kind::Table
                | Kind::TreeView
                | Kind::Slider
                | Kind::DatePicker
        )
    }

    /// Тип поля в структуре данных формы.
    pub fn data_type(self) -> &'static str {
        match self {
            Kind::InputLine | Kind::Memo | Kind::ComboBox | Kind::DatePicker => "String",
            Kind::CheckBoxes | Kind::RadioButtons => "u32",
            Kind::ListBox | Kind::ProgressBar | Kind::Table | Kind::Slider => "i64",
            _ => "()",
        }
    }
}

/// Элемент формы. Одна структура на все виды: у каждого вида
/// используются только «свои» поля (см. `props::control_props`).
#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    pub kind: Kind,
    /// Имя (идентификатор Rust) — поле в структуре данных и в `Ids`.
    pub name: String,
    /// Границы в координатах диалога (строка 0 — рамка).
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Надпись кнопки/метки, текст, начальный текст строки ввода и поля.
    pub text: String,
    /// Пункты флажков, переключателей, списка, поля со списком.
    pub items: Vec<String>,
    /// Команда кнопки: `cm::OK` или имя своей команды (`ABOUT`).
    pub command: String,
    /// Кнопка по умолчанию (нажимается по Enter).
    pub default: bool,
    /// Метка: имя элемента, к которому она привязана.
    pub link: String,
    /// Строка ввода: наибольшая длина.
    pub max_len: i64,
    /// Проверка ввода: `""`, `picture:…`, `range:a..b`, `filter:…`, `lookup:a|b`.
    pub validator: String,
    /// Строка ввода: номер списка истории (0 — без истории).
    pub history: i64,
    /// Начальное значение: флажки (маска), переключатели (номер),
    /// список (номер), полоса выполнения (значение).
    pub value: i64,
    /// Полоса выполнения и ползунок: наибольшее значение.
    pub max: i64,
    /// Ползунок: наименьшее значение и шаг стрелок.
    pub min: i64,
    pub step: i64,
    /// Строка ввода: пароль (символы скрыты `•`, копирование отключено).
    pub password: bool,
    /// Список и многострочное поле: своя вертикальная полоса прокрутки.
    pub scrollbar: bool,
    /// Список: число столбцов.
    pub columns: i64,
    /// Таблица: строка заголовков, линии сетки, правка ячеек, номера строк.
    pub header: bool,
    pub grid: bool,
    pub editable: bool,
    pub row_numbers: bool,
    /// Дерево: флажки у узлов, линии ветвей, узлы раскрыты.
    pub checks: bool,
    pub lines: bool,
    pub expanded: bool,
    /// Линия: вертикальная (иначе горизонтальная), двойная, до рамки окна.
    pub vertical: bool,
    pub double: bool,
    pub to_frame: bool,
    /// Элемент недоступен.
    pub disabled: bool,
    /// Контекст справки.
    pub help_ctx: i64,
}

impl Control {
    /// Новый элемент вида `kind` в точке (x, y) с настройками по умолчанию.
    pub fn new(kind: Kind, name: &str, x: i32, y: i32) -> Self {
        let (w, h) = kind.default_size();
        let mut c = Control {
            kind,
            name: name.to_string(),
            x,
            y,
            w,
            h,
            text: String::new(),
            items: Vec::new(),
            command: String::new(),
            default: false,
            link: String::new(),
            max_len: 64,
            validator: String::new(),
            history: 0,
            value: 0,
            max: 100,
            min: 0,
            step: 1,
            password: false,
            scrollbar: false,
            columns: 1,
            header: true,
            grid: true,
            editable: false,
            row_numbers: false,
            checks: false,
            lines: true,
            expanded: true,
            vertical: false,
            double: false,
            to_frame: false,
            disabled: false,
            help_ctx: 0,
        };
        match kind {
            Kind::StaticText => c.text = "Текст".into(),
            Kind::Label => c.text = "~М~етка".into(),
            Kind::Button => {
                c.text = "O~K~".into();
                c.command = "cm::OK".into();
            }
            Kind::CheckBoxes | Kind::RadioButtons => c.items = vec!["Первый".into(), "Второй".into()],
            Kind::ListBox => {
                c.items = vec!["Элемент 1".into(), "Элемент 2".into(), "Элемент 3".into()];
                c.scrollbar = true;
            }
            Kind::Memo => c.scrollbar = true,
            Kind::ComboBox => {
                c.items = vec!["Один".into(), "Два".into(), "Три".into()];
                c.max_len = 32;
            }
            Kind::ProgressBar | Kind::Slider => c.value = 40,
            Kind::Table => {
                // Столбцы — «заголовок:ширина», строки — ячейки через |.
                c.items = vec!["Имя:16".into(), "Телефон:14".into()];
                c.text = "Аня|123-45-67\nБорис|234-56-78\nВера|345-67-89".into();
                c.scrollbar = true;
            }
            Kind::TreeView => {
                // Узлы — по строке, вложенность — два пробела на уровень.
                c.items = ["Документы", "  Письма", "  Отчёты", "Музыка", "Фото", "  2026"].iter().map(|s| s.to_string()).collect();
                c.scrollbar = true;
            }
            _ => {}
        }
        c
    }

    /// Границы элемента.
    pub fn rect(&self) -> Rect {
        Rect::new(self.x, self.y, self.x + self.w, self.y + self.h)
    }

    pub fn to_json(&self) -> Json {
        let mut p: Vec<(&str, Json)> = vec![
            ("kind", Json::s(self.kind.id())),
            ("name", Json::s(&self.name)),
            ("x", Json::i(self.x as i64)),
            ("y", Json::i(self.y as i64)),
            ("w", Json::i(self.w as i64)),
            ("h", Json::i(self.h as i64)),
        ];
        let d = Control::new(self.kind, "", 0, 0);
        if !self.text.is_empty() {
            p.push(("text", Json::s(&self.text)));
        }
        if !self.items.is_empty() {
            p.push(("items", Json::from_strings(&self.items)));
        }
        if !self.command.is_empty() {
            p.push(("command", Json::s(&self.command)));
        }
        if self.default {
            p.push(("default", Json::Bool(true)));
        }
        if !self.link.is_empty() {
            p.push(("link", Json::s(&self.link)));
        }
        if self.max_len != d.max_len {
            p.push(("max_len", Json::i(self.max_len)));
        }
        if !self.validator.is_empty() {
            p.push(("validator", Json::s(&self.validator)));
        }
        if self.history != 0 {
            p.push(("history", Json::i(self.history)));
        }
        if self.value != 0 {
            p.push(("value", Json::i(self.value)));
        }
        if self.max != d.max {
            p.push(("max", Json::i(self.max)));
        }
        if self.min != d.min {
            p.push(("min", Json::i(self.min)));
        }
        if self.step != d.step {
            p.push(("step", Json::i(self.step)));
        }
        if self.password {
            p.push(("password", Json::Bool(true)));
        }
        p.push(("scrollbar", Json::Bool(self.scrollbar)));
        if self.columns != 1 {
            p.push(("columns", Json::i(self.columns)));
        }
        for (k, v, dv) in [
            ("header", self.header, d.header),
            ("grid", self.grid, d.grid),
            ("editable", self.editable, d.editable),
            ("row_numbers", self.row_numbers, d.row_numbers),
            ("checks", self.checks, d.checks),
            ("lines", self.lines, d.lines),
            ("expanded", self.expanded, d.expanded),
            ("vertical", self.vertical, d.vertical),
            ("double", self.double, d.double),
            ("to_frame", self.to_frame, d.to_frame),
        ] {
            if v != dv {
                p.push((k, Json::Bool(v)));
            }
        }
        if self.disabled {
            p.push(("disabled", Json::Bool(true)));
        }
        if self.help_ctx != 0 {
            p.push(("help_ctx", Json::i(self.help_ctx)));
        }
        Json::obj(p)
    }

    pub fn from_json(j: &Json) -> Result<Self, String> {
        let kind = Kind::from_id(&j.str("kind")).ok_or_else(|| format!("неизвестный вид элемента «{}»", j.str("kind")))?;
        let mut c = Control::new(kind, &j.str("name"), j.int("x", 1) as i32, j.int("y", 1) as i32);
        c.w = j.int("w", c.w as i64) as i32;
        c.h = j.int("h", c.h as i64) as i32;
        c.text = j.str("text");
        c.items = j.strings("items");
        c.command = j.str("command");
        c.default = j.bool("default", false);
        c.link = j.str("link");
        c.max_len = j.int("max_len", c.max_len);
        c.validator = j.str("validator");
        c.history = j.int("history", 0);
        c.value = j.int("value", 0);
        c.max = j.int("max", c.max);
        c.min = j.int("min", c.min);
        c.step = j.int("step", c.step).max(1);
        c.password = j.bool("password", false);
        c.scrollbar = j.bool("scrollbar", c.scrollbar);
        c.columns = j.int("columns", 1).max(1);
        c.header = j.bool("header", c.header);
        c.grid = j.bool("grid", c.grid);
        c.editable = j.bool("editable", c.editable);
        c.row_numbers = j.bool("row_numbers", c.row_numbers);
        c.checks = j.bool("checks", c.checks);
        c.vertical = j.bool("vertical", c.vertical);
        c.double = j.bool("double", c.double);
        c.to_frame = j.bool("to_frame", c.to_frame);
        c.lines = j.bool("lines", c.lines);
        c.expanded = j.bool("expanded", c.expanded);
        c.disabled = j.bool("disabled", false);
        c.help_ctx = j.int("help_ctx", 0);
        Ok(c)
    }
}

/// Столбец таблицы из записи «Заголовок:ширина» (ширина не обязательна).
pub fn parse_column(s: &str) -> (String, Option<i32>) {
    match s.rsplit_once(':') {
        Some((t, w)) if w.trim().parse::<i32>().is_ok() => (t.trim().to_string(), w.trim().parse::<i32>().ok().map(|w| w.clamp(1, 200))),
        _ => (s.trim().to_string(), None),
    }
}

impl Control {
    /// Таблица: заголовки и ширины столбцов (ширина по умолчанию — по
    /// самому длинному тексту столбца).
    pub fn table_columns(&self) -> Vec<(String, i32)> {
        let rows = self.table_rows();
        self.items
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let (t, w) = parse_column(s);
                let auto = rows.iter().map(|r| r.get(i).map(|c| c.chars().count()).unwrap_or(0)).max().unwrap_or(0).max(t.chars().count()) as i32 + 1;
                (t, w.unwrap_or(auto.min(40)))
            })
            .collect()
    }

    /// Таблица: строки данных (ячейки через `|`), дополненные до числа столбцов.
    pub fn table_rows(&self) -> Vec<Vec<String>> {
        let n = self.items.len();
        self.text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let mut r: Vec<String> = l.split('|').map(|c| c.trim().to_string()).collect();
                r.resize(n.max(r.len()), String::new());
                r
            })
            .collect()
    }
}

/// Узел дерева, разобранный из строк с отступами.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeItem {
    pub text: String,
    pub children: Vec<TreeItem>,
}

/// Строки с отступом (два пробела на уровень) → дерево.
pub fn parse_tree(items: &[String]) -> Vec<TreeItem> {
    fn depth(s: &str) -> usize {
        (s.len() - s.trim_start().len()) / 2
    }
    fn build(items: &[String], i: &mut usize, d: usize) -> Vec<TreeItem> {
        let mut out = Vec::new();
        while *i < items.len() && depth(&items[*i]) >= d {
            let text = items[*i].trim().to_string();
            *i += 1;
            let children = build(items, i, d + 1);
            out.push(TreeItem { text, children });
        }
        out
    }
    let items: Vec<String> = items.iter().filter(|s| !s.trim().is_empty()).cloned().collect();
    let mut i = 0;
    build(&items, &mut i, 0)
}
