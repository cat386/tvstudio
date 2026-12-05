//! Конструкторы виджетов tvision-rs и их методы → элементы формы.

use crate::model::{Control, Kind, BUILTIN_COMMANDS};

use super::expr::Expr;
use super::run::Run;
use super::value::{has_path_end, path_name, some_var, strip_unwraps, PendingControl, Value};

impl Run<'_> {
    pub(super) fn rect(&mut self, e: Option<&Expr>) -> Option<(i32, i32, i32, i32)> {
        match self.eval(e?) {
            Value::Rect(a, b, c, d) => Some((a, b, c, d)),
            _ => None,
        }
    }

    fn text(&mut self, e: Option<&Expr>) -> String {
        let Some(e) = e else { return String::new() };
        match self.eval(e) {
            Value::Str(s) => s,
            _ => match e {
                Expr::Path(p) => format!("{{{}}}", p.join("::")),
                _ => "…".into(),
            },
        }
    }

    fn strings(&mut self, e: Option<&Expr>) -> Vec<String> {
        match e.map(|x| self.eval(x)) {
            Some(Value::Arr(v)) => v.into_iter().map(|x| x.str().unwrap_or_else(|| "?".into())).collect(),
            _ => vec!["?".into()],
        }
    }

    fn command(&mut self, e: Option<&Expr>) -> String {
        let Some(e) = e else { return "cm::OK".into() };
        if let Expr::Path(p) = e {
            if p.len() == 2 && p[0] == "cm" {
                let n = format!("cm::{}", p[1]);
                if BUILTIN_COMMANDS.iter().any(|(b, _, _)| *b == n) {
                    return n;
                }
            }
            if p.len() == 1 {
                if let Some(Value::Int(v)) = self.globals.get(&p[0]) {
                    self.commands.push((p[0].clone(), *v));
                    return p[0].clone();
                }
            }
        }
        match self.eval(e) {
            Value::Int(n) if (1..=65535).contains(&n) => n.to_string(),
            _ => {
                self.notes.push("у кнопки команда, которую не удалось вычислить — поставлена cm::OK".into());
                "cm::OK".into()
            }
        }
    }

    fn ctl(&self, kind: Kind, r: (i32, i32, i32, i32)) -> Control {
        let mut c = Control::new(kind, "", r.0, r.1);
        c.w = (r.2 - r.0).max(1);
        c.h = (r.3 - r.1).max(1);
        // Полосу прокрутки элемента добавим, только если она найдётся рядом.
        c.scrollbar = false;
        c.text.clear();
        c.items.clear();
        c
    }

    /// Вызов функции: замыкание программы, `Some(…)`, `Box::new(…)`,
    /// `Rect::new(…)`, столбец и модель таблицы или конструктор виджета.
    pub(super) fn call(&mut self, f: &Expr, a: &[Expr]) -> Value {
        if let Some(n) = path_name(f) {
            if self.closures.contains_key(&n) {
                return self.call_closure(&n, a);
            }
        }
        let Expr::Path(p) = f else { return Value::Unknown };
        let n = p.len();
        let last2 = if n >= 2 { (p[n - 2].as_str(), p[n - 1].as_str()) } else { ("", p.first().map(|s| s.as_str()).unwrap_or("")) };
        match last2 {
            ("", "Some") | ("Box", "new") => a.first().map(|x| self.eval(x)).unwrap_or(Value::Unknown),
            ("Rect", "new") => {
                let v: Vec<Option<i64>> = a.iter().map(|x| self.eval(x).int()).collect();
                match v.as_slice() {
                    [Some(a), Some(b), Some(c), Some(d)] => Value::Rect(*a as i32, *b as i32, *c as i32, *d as i32),
                    _ => Value::Unknown,
                }
            }
            ("TableColumn", "new") => Value::Col(a.first().and_then(|x| self.eval(x).int()).unwrap_or(12) as i32, None),
            ("VecTableModel", "new") => Value::Model(self.strings(a.first())),
            _ => self.widget(last2, a),
        }
    }

    /// Виджет tvision-rs по имени конструктора (`Тип`, `метод`): элемент формы,
    /// который ещё предстоит добавить в диалог.
    fn widget(&mut self, last2: (&str, &str), a: &[Expr]) -> Value {
        let pend = |c: Control| Value::Ctl(Box::new(PendingControl::new(c)));
        match last2 {
            ("StaticText", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let mut c = self.ctl(Kind::StaticText, r);
                c.text = self.text(a.get(1));
                pend(c)
            }
            ("Label", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let mut c = self.ctl(Kind::Label, r);
                c.text = self.text(a.get(1));
                let link = a.get(2).and_then(some_var);
                Value::Ctl(Box::new(PendingControl { link, ..PendingControl::new(c) }))
            }
            ("Button", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let mut c = self.ctl(Kind::Button, r);
                c.text = self.text(a.get(1));
                c.command = self.command(a.get(2));
                c.default = a.get(3).map(|x| has_path_end(x, "DEFAULT")).unwrap_or(false);
                pend(c)
            }
            ("InputLine", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let mut c = self.ctl(Kind::InputLine, r);
                c.max_len = a.get(1).and_then(|x| self.eval(x).int()).unwrap_or(64).max(1);
                pend(c)
            }
            (_, "check_boxes") | (_, "radio_buttons") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let mut c = self.ctl(if last2.1 == "check_boxes" { Kind::CheckBoxes } else { Kind::RadioButtons }, r);
                c.items = self.strings(a.get(1));
                pend(c)
            }
            ("ListBox", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let mut c = self.ctl(Kind::ListBox, r);
                c.columns = a.get(1).and_then(|x| self.eval(x).int()).unwrap_or(1).clamp(1, 16);
                let sb = a.get(2).and_then(some_var);
                Value::Ctl(Box::new(PendingControl { sb, ..PendingControl::new(c) }))
            }
            ("Memo", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let c = self.ctl(Kind::Memo, r);
                let sb = a.get(2).and_then(some_var);
                Value::Ctl(Box::new(PendingControl { sb, ..PendingControl::new(c) }))
            }
            ("ScrollBar", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                pend(self.ctl(Kind::ScrollBar, r))
            }
            ("Line", "new") | ("Line", "horizontal") | ("Line", "vertical") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let mut c = self.ctl(Kind::Line, r);
                // Line::new — вертикальная, если шириной в 1 клетку и выше, чем шире.
                c.vertical = match last2.1 {
                    "vertical" => true,
                    "horizontal" => false,
                    _ => c.w == 1 && c.h > 1,
                };
                pend(c)
            }
            ("Slider", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let mut c = self.ctl(Kind::Slider, r);
                c.min = a.get(1).and_then(|x| self.eval(x).int()).unwrap_or(0);
                c.max = a.get(2).and_then(|x| self.eval(x).int()).unwrap_or(100).max(c.min);
                c.value = c.min;
                pend(c)
            }
            ("DatePicker", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let mut c = self.ctl(Kind::DatePicker, r);
                // Date::new(год, месяц, день) — дата формы; Date::today() и прочее — «сегодня».
                if let Some(Expr::Call(f, args)) = a.get(1).map(strip_unwraps) {
                    if matches!(&**f, Expr::Path(p) if p.last().is_some_and(|s| s == "new")) {
                        let n: Vec<Option<i64>> = args.iter().map(|x| self.eval(x).int()).collect();
                        if let [Some(y), Some(m), Some(d)] = n[..] {
                            if let Some(date) = tvision::Date::new(y as i32, m as u32, d as u32) {
                                c.text = date.to_string();
                            }
                        }
                    }
                }
                pend(c)
            }
            ("ProgressBar", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let mut c = self.ctl(Kind::ProgressBar, r);
                c.max = a.get(1).and_then(|x| self.eval(x).int()).unwrap_or(100).max(1);
                c.value = 0;
                pend(c)
            }
            ("Combo", "new") | ("History", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let combo = last2.0 == "Combo";
                let mut c = self.ctl(Kind::ScrollBar, r); // временно; сольётся со строкой ввода
                if combo {
                    c.items = self.strings(a.get(3));
                }
                let hist = if combo { 0 } else { a.get(2).and_then(|x| self.eval(x).int()).unwrap_or(1) };
                let target = a.get(1).and_then(path_name);
                Value::Ctl(Box::new(PendingControl {
                    target: target.map(|t| format!("{}{}", if combo { "combo:" } else { "hist:" }, t)),
                    hist,
                    ..PendingControl::new(c)
                }))
            }
            ("Table", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let mut c = self.ctl(Kind::Table, r);
                if let Value::Model(h) = a.get(1).map(|x| self.eval(x)).unwrap_or(Value::Unknown) {
                    c.items = h;
                }
                c.text.clear();
                c.header = true;
                let sb = a.get(2).and_then(some_var);
                Value::Ctl(Box::new(PendingControl { sb, ..PendingControl::new(c) }))
            }
            ("TreeView", "new") => {
                let Some(r) = self.rect(a.first()) else { return Value::Unknown };
                let c = self.ctl(Kind::TreeView, r);
                let sb = a.get(2).and_then(some_var);
                self.notes.push("узлы дерева строятся в программе — на форме дерево пустое".into());
                Value::Ctl(Box::new(PendingControl { sb, ..PendingControl::new(c) }))
            }
            _ => Value::Unknown,
        }
    }

    /// Метод, вызванный у ещё не добавленного виджета (в цепочке или отдельно).
    pub(super) fn apply(&mut self, p: &mut PendingControl, m: &str, a: &[Expr]) {
        let c = &mut p.c;
        match m {
            "set_text" => c.text = self.text(a.first()),
            "set_items" => c.items = self.strings(a.first()),
            "set_value" | "focus_item" => c.value = a.first().and_then(|x| self.eval(x).int()).unwrap_or(0),
            "with_validator" => {
                c.validator = match a.first() {
                    Some(Expr::Call(f, args)) => match &**f {
                        Expr::Path(pp) if pp.last().map(|s| s == "new").unwrap_or(false) && pp.len() >= 2 => {
                            let kind = pp[pp.len() - 2].as_str();
                            match kind {
                                "FilterValidator" => self.eval(&args[0]).str().map(|s| format!("filter:{}", s)).unwrap_or_default(),
                                "PictureValidator" => self.eval(&args[0]).str().map(|s| format!("picture:{}", s)).unwrap_or_default(),
                                "RangeValidator" => match (args.first().map(|x| self.eval(x).int()), args.get(1).map(|x| self.eval(x).int())) {
                                    (Some(Some(lo)), Some(Some(hi))) => format!("range:{}..{}", lo, hi),
                                    _ => String::new(),
                                },
                                "StringLookupValidator" => format!("lookup:{}", self.strings(args.first()).join("|")),
                                _ => String::new(),
                            }
                        }
                        _ => String::new(),
                    },
                    _ => String::new(),
                };
                if c.validator.is_empty() {
                    self.notes.push(format!("своя проверка ввода у «{}» осталась в коде", c.kind.title()));
                }
            }
            "checkboxes" => c.checks = a.first().map(|x| has_path_end(x, "true")).unwrap_or(true),
            "lines" => c.lines = a.first().map(|x| has_path_end(x, "true")).unwrap_or(true),
            "header" => c.header = a.first().map(|x| has_path_end(x, "true")).unwrap_or(true),
            "double" if c.kind == Kind::Line => c.double = true,
            "password" if c.kind == Kind::InputLine => c.password = true,
            "with_value" if c.kind == Kind::Slider => c.value = a.first().and_then(|x| self.eval(x).int()).unwrap_or(c.value),
            "with_step" if c.kind == Kind::Slider => c.step = a.first().and_then(|x| self.eval(x).int()).unwrap_or(1).max(1),
            "with_suffix" if c.kind == Kind::Slider => c.text = self.text(a.first()),
            "to_frame" if c.kind == Kind::Line => c.to_frame = true,
            "grid" => c.grid = a.first().map(|x| has_path_end(x, "true")).unwrap_or(true),
            "editable" => c.editable = a.first().map(|x| has_path_end(x, "true")).unwrap_or(true),
            "row_numbers" => c.row_numbers = a.first().map(|x| has_path_end(x, "true")).unwrap_or(true),
            "with_columns" => {
                if let Some(Value::Arr(cols)) = a.first().map(|x| self.eval(x)) {
                    let heads = c.items.clone();
                    c.items = cols
                        .iter()
                        .enumerate()
                        .map(|(i, v)| {
                            let (w, t) = match v {
                                Value::Col(w, t) => (*w, t.clone()),
                                _ => (12, None),
                            };
                            let title = t.or_else(|| heads.get(i).cloned()).unwrap_or_else(|| format!("Столбец {}", i + 1));
                            format!("{}:{}", title, w)
                        })
                        .collect();
                }
            }
            _ => {}
        }
    }
}
