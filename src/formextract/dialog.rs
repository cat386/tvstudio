//! Начало и завершение формы, добавление элементов в диалог.

use std::collections::HashMap;

use crate::model::{is_ident, Form, FormClass, Kind};

use super::expr::Expr;
use super::run::{Extracted, Run};
use super::value::{path_name, PendingControl, Value};
use super::UNRECOGNIZED;

impl Run<'_> {
    /// Добавить в диалог элемент из выражения `x` под именем `var`.
    pub(super) fn add(&mut self, x: &Expr, var: Option<String>) {
        let v = match path_name(x).and_then(|n| self.pending.remove(&n)) {
            Some(p) => Value::Ctl(Box::new(p)),
            None => self.eval(x),
        };
        match v {
            Value::Ctl(p) => {
                let mut p = *p;
                p.sb_i = p.sb.as_ref().and_then(|v| self.var_idx.get(v).copied());
                p.link_i = p.link.as_ref().and_then(|v| self.var_idx.get(v).copied());
                p.target_i = p.target.as_ref().and_then(|t| t.split_once(':')).and_then(|(_, v)| self.var_idx.get(v).copied());
                if let Some(v) = &var {
                    self.var_idx.insert(v.clone(), self.items.len());
                }
                self.items.push((var, p));
            }
            _ => {
                let what: String = self.cur.split_whitespace().collect::<Vec<_>>().join(" ");
                let what: String = what.chars().take(70).collect();
                self.notes.push(format!("{UNRECOGNIZED}{what}"));
            }
        }
    }

    /// Начать форму по `Dialog::…` или `Window::new`.
    pub(super) fn start_form(&mut self, f: &Expr, a: &[Expr], var: &str, class: FormClass) {
        self.finish();
        let Expr::Path(p) = f else { return };
        let ctor = p.last().map(|s| s.as_str()).unwrap_or("");
        let mut form = Form::new("", "");
        form.class = class;
        if class == FormClass::Window {
            if let Some((x, y, x2, y2)) = self.rect(a.first()) {
                form.x = x;
                form.y = y;
                form.w = x2 - x;
                form.h = y2 - y;
            }
            form.centered = false;
            form.title = match a.get(1).map(|e| (e, self.eval(e))) {
                Some((_, Value::Str(s))) => s,
                Some((Expr::Path(p), _)) => format!("{{{}}}", p.join("::")),
                _ => String::new(),
            };
            if let Some(n) = a.get(2).and_then(|e| self.eval(e).int()) {
                form.number = n as i16;
            }
            self.form = Some(form);
            self.dvar = Some(var.to_string());
            return;
        }
        let title_e = if ctor == "centered" { a.get(2) } else { a.get(1) };
        if ctor == "centered" {
            // Размер, который вычисляется во время работы, — образец 60×16.
            for (k, dflt) in [(0usize, 60i64), (1, 16)] {
                let v = a.get(k).map(|x| self.eval(x)).and_then(|v| v.int());
                let v = match v {
                    Some(v) => v,
                    None => {
                        if let Some(n) = a.get(k).and_then(path_name) {
                            self.env.insert(n, Value::Int(dflt));
                        }
                        self.notes.push(format!("размер диалога вычисляется во время работы — взят образец {}", dflt));
                        dflt
                    }
                };
                if k == 0 {
                    form.w = v as i32;
                } else {
                    form.h = v as i32;
                }
            }
            form.centered = true;
        } else if let Some((x, y, x2, y2)) = self.rect(a.first()) {
            form.x = x;
            form.y = y;
            form.w = x2 - x;
            form.h = y2 - y;
            form.centered = false;
        }
        form.title = match title_e.map(|e| (e, self.eval(e))) {
            Some((_, Value::Str(s))) => s,
            Some((Expr::Path(p), _)) => format!("{{{}}}", p.join("::")),
            _ => String::new(),
        };
        self.form = Some(form);
        self.dvar = Some(var.to_string());
    }

    pub(super) fn start_dialog(&mut self, f: &Expr, a: &[Expr], var: &str) {
        self.start_form(f, a, var, FormClass::Dialog);
    }

    /// Закончить текущую форму: связи, полосы прокрутки, имена.
    pub(super) fn finish(&mut self) {
        let Some(mut form) = self.form.take() else { return };
        let items = std::mem::take(&mut self.items);
        self.var_idx.clear();
        let mut notes = std::mem::take(&mut self.notes);
        let commands = std::mem::take(&mut self.commands);
        // Обычное окно со своими видами (наследники View) — не форма:
        // без них окно потеряло бы смысл, поэтому оставляем его в коде.
        if form.class == FormClass::Window && notes.iter().any(|n| n.starts_with(UNRECOGNIZED)) {
            self.dvar = None;
            return;
        }
        // Переменная → номер элемента.
        let mut ctls: Vec<PendingControl> = Vec::new();
        let mut var_of: HashMap<String, usize> = HashMap::new();
        let mut removed = vec![false; items.len()];
        for (i, (var, p)) in items.iter().enumerate() {
            if let Some(v) = var {
                var_of.insert(v.clone(), i);
            }
            ctls.push(p.clone());
        }
        // Полоса прокрутки рядом со списком/полем/таблицей/деревом — внутрь элемента.
        for i in 0..ctls.len() {
            let Some(j) = ctls[i].sb_i else { continue };
            let (c, s) = (&ctls[i].c, &ctls[j].c);
            if s.kind == Kind::ScrollBar && s.x == c.x + c.w && s.y == c.y && s.h == c.h && s.w == 1 {
                ctls[i].c.w += 1;
                ctls[i].c.scrollbar = true;
                removed[j] = true;
            }
        }
        // Combo и History — к своей строке ввода.
        for i in 0..ctls.len() {
            let Some(t) = ctls[i].target.clone() else { continue };
            removed[i] = true;
            let combo = t.starts_with("combo:");
            let Some(j) = ctls[i].target_i else { continue };
            let side = ctls[i].c.clone();
            let hist = ctls[i].hist;
            let il = &mut ctls[j].c;
            if il.kind == Kind::InputLine && side.y == il.y && side.x == il.x + il.w {
                il.w += side.w;
                if combo {
                    il.kind = Kind::ComboBox;
                    il.items = side.items.clone();
                } else {
                    il.history = hist;
                }
            } else {
                notes.push("кнопка списка/истории не рядом со строкой ввода — пропущена".into());
            }
        }
        // Имена: из переменных программы, иначе — по виду элемента (button1, button2…).
        let mut names: Vec<String> = Vec::new();
        for (var, p) in items.iter() {
            let named = var.clone().filter(|v| is_ident(v));
            let name = match named {
                Some(v) if !names.contains(&v) => v,
                Some(v) => (2..).map(|k| format!("{}{}", v, k)).find(|n| !names.contains(n)).unwrap(),
                None => (1..).map(|k| format!("{}{}", p.c.kind.prefix(), k)).find(|n| !names.contains(n)).unwrap(),
            };
            names.push(name);
        }
        for (i, p) in ctls.iter().enumerate() {
            if removed[i] {
                continue;
            }
            let mut c = p.c.clone();
            c.name = names[i].clone();
            if c.kind == Kind::Label {
                c.link = p.link_i.filter(|&j| !removed[j]).map(|j| names[j].clone()).unwrap_or_default();
            }
            form.controls.push(c);
        }
        // Метки ссылаются только на оставшиеся элементы.
        let alive: Vec<String> = form.controls.iter().map(|c| c.name.clone()).collect();
        for c in form.controls.iter_mut() {
            if !c.link.is_empty() && !alive.contains(&c.link) {
                c.link.clear();
            }
        }
        notes.sort();
        notes.dedup();
        form.name = self.base_name.clone();
        self.done.push(Extracted { form, notes, commands });
        self.dvar = None;
    }
}
