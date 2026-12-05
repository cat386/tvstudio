//! Форма: диалог или окно с элементами, палитра, порядок построения.

use std::path::Path;

use crate::json::Json;

use super::{is_ident, Control, Kind};

/// Цвет диалога.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pal {
    Gray,
    Blue,
    Cyan,
}

impl Pal {
    pub fn id(self) -> &'static str {
        match self {
            Pal::Gray => "gray",
            Pal::Blue => "blue",
            Pal::Cyan => "cyan",
        }
    }
    pub fn from_id(s: &str) -> Option<Pal> {
        match s.trim().to_lowercase().as_str() {
            "gray" | "серый" | "серая" => Some(Pal::Gray),
            "blue" | "синий" | "синяя" => Some(Pal::Blue),
            "cyan" | "бирюзовый" | "бирюзовая" => Some(Pal::Cyan),
            _ => None,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Pal::Gray => "серый",
            Pal::Blue => "синий",
            Pal::Cyan => "бирюзовый",
        }
    }
    pub fn palette(self) -> &'static [u8] {
        use tvision::color::palettes;
        match self {
            Pal::Gray => palettes::GRAY_DIALOG,
            Pal::Blue => palettes::BLUE_DIALOG,
            Pal::Cyan => palettes::CYAN_DIALOG,
        }
    }
}

/// Из какого класса tvision-rs строится форма.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FormClass {
    /// `Dialog` — модальный диалог: `run()` показывает его и ждёт
    /// OK / Отмены; Enter нажимает кнопку по умолчанию, Esc — Отмена.
    #[default]
    Dialog,
    /// `Window` — немодальное окно на рабочем столе: `open()` вставляет
    /// его и сразу возвращается; окно двигают, закрывают (и, если можно,
    /// растягивают), команды кнопок идут обработчику программы.
    Window,
}

impl FormClass {
    pub const ALL: [FormClass; 2] = [FormClass::Dialog, FormClass::Window];

    pub fn id(self) -> &'static str {
        match self {
            FormClass::Dialog => "Dialog",
            FormClass::Window => "Window",
        }
    }
    pub fn from_id(s: &str) -> Option<FormClass> {
        match s.trim().to_lowercase().as_str() {
            "dialog" | "диалог" | "" => Some(FormClass::Dialog),
            "window" | "окно" => Some(FormClass::Window),
            _ => None,
        }
    }
    /// Подпись для пользователя.
    pub fn title(self) -> &'static str {
        match self {
            FormClass::Dialog => "Диалог (Dialog, модальный)",
            FormClass::Window => "Окно (Window, немодальное)",
        }
    }
}

/// Форма — диалог (`Dialog`) или окно (`Window`).
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    /// Имя формы (модуль `forms::<name>`).
    pub name: String,
    /// Заголовок окна.
    pub title: String,
    /// Положение и размер (с рамкой).
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Центрировать при показе.
    pub centered: bool,
    pub palette: Pal,
    pub help_ctx: i64,
    /// Класс: диалог или окно.
    pub class: FormClass,
    /// Окно: номер (Alt+1…9), 0 — без номера.
    pub number: i16,
    /// Окно: можно растягивать и распахивать.
    pub resizable: bool,
    /// Элементы в порядке перехода по Tab.
    pub controls: Vec<Control>,
}

impl Form {
    pub fn new(name: &str, title: &str) -> Self {
        Form {
            name: name.into(),
            title: title.into(),
            x: 10,
            y: 3,
            w: 50,
            h: 14,
            centered: true,
            palette: Pal::Gray,
            help_ctx: 0,
            class: FormClass::Dialog,
            number: 0,
            resizable: true,
            controls: Vec::new(),
        }
    }

    /// Новый элемент вида `kind` с уникальным именем.
    pub fn new_control(&self, kind: Kind, x: i32, y: i32) -> Control {
        Control::new(kind, &self.unique_name(kind.prefix()), x, y)
    }

    /// Уникальное имя вида `prefix1`, `prefix2`…
    pub fn unique_name(&self, prefix: &str) -> String {
        (1..).map(|n| format!("{}{}", prefix, n)).find(|n| self.find(n).is_none()).unwrap()
    }

    /// Номер элемента по имени.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.controls.iter().position(|c| c.name == name)
    }

    /// Самый верхний элемент, накрывающий точку (координаты диалога).
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.controls.iter().rposition(|c| c.rect().contains(tvision::Point::new(x, y)))
    }

    /// Элементы с данными (порядок — порядок полей в структуре данных).
    pub fn data_controls(&self) -> Vec<&Control> {
        build_order(self).into_iter().map(|i| &self.controls[i]).filter(|c| c.kind.has_data()).collect()
    }

    /// Проверка формы перед генерацией кода: список предупреждений.
    pub fn check(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !is_ident(&self.name) {
            out.push(format!("имя формы «{}» не годится как идентификатор Rust", self.name));
        }
        let mut names = std::collections::HashSet::new();
        for c in &self.controls {
            if !is_ident(&c.name) {
                out.push(format!("имя «{}» не годится как идентификатор Rust", c.name));
            }
            if !names.insert(c.name.clone()) {
                out.push(format!("имя «{}» повторяется", c.name));
            }
            if c.kind == Kind::Label && !c.link.is_empty() && self.find(&c.link).is_none() {
                out.push(format!("метка «{}» привязана к несуществующему элементу «{}»", c.name, c.link));
            }
            if c.x < 1 || c.y < 1 || c.x + c.w > self.w - 1 || c.y + c.h > self.h - 1 {
                out.push(format!("элемент «{}» выходит за рамку формы", c.name));
            }
            if c.w < 1 || c.h < 1 {
                out.push(format!("у элемента «{}» нулевой размер", c.name));
            }
        }
        out
    }

    pub fn to_json(&self) -> Json {
        Json::obj(vec![
            ("format", Json::s("tvstudio-form")),
            ("version", Json::i(1)),
            ("name", Json::s(&self.name)),
            ("title", Json::s(&self.title)),
            ("x", Json::i(self.x as i64)),
            ("y", Json::i(self.y as i64)),
            ("w", Json::i(self.w as i64)),
            ("h", Json::i(self.h as i64)),
            ("centered", Json::Bool(self.centered)),
            ("palette", Json::s(self.palette.id())),
            ("help_ctx", Json::i(self.help_ctx)),
            ("class", Json::s(self.class.id())),
            ("number", Json::i(self.number as i64)),
            ("resizable", Json::Bool(self.resizable)),
            ("controls", Json::Arr(self.controls.iter().map(|c| c.to_json()).collect())),
        ])
    }

    pub fn from_json(j: &Json) -> Result<Self, String> {
        let mut f = Form::new(&j.str("name"), &j.str("title"));
        f.x = j.int("x", 10) as i32;
        f.y = j.int("y", 3) as i32;
        f.w = j.int("w", 50) as i32;
        f.h = j.int("h", 14) as i32;
        f.centered = j.bool("centered", true);
        f.palette = Pal::from_id(&j.str("palette")).unwrap_or(Pal::Gray);
        f.help_ctx = j.int("help_ctx", 0);
        f.class = FormClass::from_id(&j.str("class")).unwrap_or_default();
        f.number = j.int("number", 0).clamp(0, 9) as i16;
        f.resizable = j.bool("resizable", true);
        for c in j.arr("controls") {
            f.controls.push(Control::from_json(c)?);
        }
        Ok(f)
    }

    /// Загрузить форму из файла `*.tvf` (YAML; файлы старых версий — TOML или JSON).
    pub fn load(path: &Path) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        Form::from_json(&crate::yaml::parse_document(&s).map_err(|e| format!("{}: {}", path.display(), e))?)
    }

    /// Сохранить форму в YAML.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let text = crate::yaml::to_string(&self.to_json());
        crate::fileio::write_atomic(path, &text).map_err(|e| format!("{}: {}", path.display(), e))
    }
}

/// Порядок вставки элементов в диалог: сначала все элементы, кроме меток
/// (в порядке Tab), затем метки — так метка всегда находит свой элемент.
pub fn build_order(f: &Form) -> Vec<usize> {
    let mut v: Vec<usize> = (0..f.controls.len()).filter(|&i| f.controls[i].kind != Kind::Label).collect();
    v.extend((0..f.controls.len()).filter(|&i| f.controls[i].kind == Kind::Label));
    v
}

/// Форма «О программе» нового проекта.
pub fn about_form(title: &str) -> Form {
    let mut f = Form::new("about", "О программе");
    f.w = 40;
    f.h = 11;
    let mut t = Control::new(Kind::StaticText, "info", 3, 2);
    t.w = 34;
    t.h = 4;
    t.text = format!("\x03{}\n\n\x03Создано в TV Studio\n\x03на tvision-rs", title);
    f.controls.push(t);
    let mut b = Control::new(Kind::Button, "ok", 14, 7);
    b.default = true;
    f.controls.push(b);
    f
}
