//! Интерпретатор: окружение, вычисление выражений, операторы блока,
//! циклы `for` и замыкания.

use std::collections::HashMap;

use crate::model::{Form, FormClass, Pal};
use crate::rustlex::{Tk, Tok};

use super::expr::{Expr, ExprParser};
use super::value::{has_path_end, path_name, PendingControl, Value};

/// Извлечённая форма и что о ней стоит знать.
#[derive(Clone, Debug)]
pub struct Extracted {
    pub form: Form,
    pub notes: Vec<String>,
    /// Имена констант-команд, которые встретились у кнопок.
    pub commands: Vec<(String, i64)>,
}

pub(super) struct Run<'a> {
    pub(super) t: &'a [Tok],
    pub(super) src: &'a str,
    /// Текст текущего оператора (для замечаний).
    pub(super) cur: String,
    pub(super) globals: &'a HashMap<String, Value>,
    pub(super) env: HashMap<String, Value>,
    pub(super) dvar: Option<String>,
    pub(super) form: Option<Form>,
    pub(super) items: Vec<(Option<String>, PendingControl)>,
    /// Переменная → номер последнего добавленного под этим именем элемента.
    pub(super) var_idx: HashMap<String, usize>,
    /// Замыкания `let f = |a, b| …`: параметры и тело (диапазон лексем, блок ли).
    pub(super) closures: HashMap<String, (Vec<String>, usize, usize, bool)>,
    pub(super) pending: HashMap<String, PendingControl>,
    pub(super) notes: Vec<String>,
    pub(super) commands: Vec<(String, i64)>,
    pub(super) done: Vec<Extracted>,
    pub(super) base_name: String,
}

impl<'a> Run<'a> {
    pub(super) fn lookup(&self, name: &str) -> Value {
        self.env.get(name).cloned().or_else(|| self.globals.get(name).cloned()).unwrap_or(Value::Unknown)
    }

    pub(super) fn eval(&mut self, e: &Expr) -> Value {
        match e {
            Expr::Num(n) => Value::Int(*n),
            Expr::Str(s) => Value::Str(s.clone()),
            Expr::Chr(c) => Value::Str(c.to_string()),
            Expr::Neg(x) => match self.eval(x) {
                Value::Int(n) => Value::Int(-n),
                _ => Value::Unknown,
            },
            Expr::Path(p) if p.len() == 1 => self.lookup(&p[0]),
            Expr::Path(p) => self.globals.get(&p.join("::")).cloned().unwrap_or(Value::Unknown),
            Expr::Bin(op, a, b) => match (self.eval(a), self.eval(b)) {
                (Value::Int(x), Value::Int(y)) => Value::Int(match *op {
                    "+" => x + y,
                    "-" => x - y,
                    "*" => x * y,
                    "/" if y != 0 => x / y,
                    "%" if y != 0 => x % y,
                    "|" => x | y,
                    "<<" => x << y.clamp(0, 62),
                    ">>" => x >> y.clamp(0, 62),
                    _ => return Value::Unknown,
                }),
                _ => Value::Unknown,
            },
            Expr::Range(a, b) => match (self.eval(a), self.eval(b)) {
                (Value::Int(x), Value::Int(y)) if y - x <= 500 => Value::Arr((x..y).map(Value::Int).collect()),
                _ => Value::Unknown,
            },
            Expr::Arr(v) => Value::Arr(v.iter().map(|x| self.eval(x)).collect()),
            Expr::Tuple(v) => Value::Tuple(v.iter().map(|x| self.eval(x)).collect()),
            Expr::Mac(m, a) if m == "format" => a.first().map(|x| self.eval(x)).unwrap_or(Value::Unknown),
            Expr::Mac(m, a) if m == "vec" => Value::Arr(a.iter().map(|x| self.eval(x)).collect()),
            Expr::Method(r, m, a) => self.method(r, m, a),
            Expr::Call(f, a) => self.call(f, a),
            _ => Value::Unknown,
        }
    }

    pub(super) fn method(&mut self, r: &Expr, m: &str, a: &[Expr]) -> Value {
        let rv = self.eval(r);
        match (rv, m) {
            (Value::Ctl(mut p), _) => {
                self.apply(&mut p, m, a);
                Value::Ctl(p)
            }
            (Value::Col(w, t), "title") => Value::Col(w, a.first().and_then(|x| self.eval(x).str()).or(t)),
            (v @ Value::Col(..), _) => v,
            (v @ Value::Model(_), _) => v,
            (
                v,
                "iter" | "into_iter" | "to_vec" | "clone" | "to_string" | "into" | "to_owned" | "as_str" | "collect" | "copied" | "cloned" | "trim",
            ) => v,
            // .map(|s| s.to_string()) над строками — те же строки.
            (Value::Arr(v), "map") if v.iter().all(|x| matches!(x, Value::Str(_))) => Value::Arr(v),
            (Value::Arr(v), "enumerate") => Value::Arr(v.into_iter().enumerate().map(|(i, x)| Value::Tuple(vec![Value::Int(i as i64), x])).collect()),
            (Value::Arr(v), "len") => Value::Int(v.len() as i64),
            (Value::Str(s), "len") => Value::Int(s.chars().count() as i64),
            (Value::Int(x), "max") => a.first().and_then(|y| self.eval(y).int()).map(|y| Value::Int(x.max(y))).unwrap_or(Value::Unknown),
            (Value::Int(x), "min") => a.first().and_then(|y| self.eval(y).int()).map(|y| Value::Int(x.min(y))).unwrap_or(Value::Unknown),
            (Value::Int(x), "clamp") => match (a.first().and_then(|y| self.eval(y).int()), a.get(1).and_then(|y| self.eval(y).int())) {
                (Some(lo), Some(hi)) if lo <= hi => Value::Int(x.clamp(lo, hi)),
                _ => Value::Unknown,
            },
            _ => Value::Unknown,
        }
    }

    /// Вызов замыкания: параметры связываются с аргументами; если передан
    /// диалог (`&mut d`), внутри он доступен под именем параметра.
    pub(super) fn call_closure(&mut self, name: &str, a: &[Expr]) -> Value {
        let Some((params, cb, ce, is_block)) = self.closures.get(name).cloned() else { return Value::Unknown };
        let saved_env = self.env.clone();
        let saved_dvar = self.dvar.clone();
        for (pn, arg) in params.iter().zip(a) {
            if path_name(arg).is_some() && path_name(arg) == self.dvar {
                self.dvar = Some(pn.clone());
                continue;
            }
            let v = self.eval(arg);
            self.bind(std::slice::from_ref(pn), v);
        }
        let out = if is_block {
            self.block(cb, ce, 2);
            Value::Unknown
        } else {
            let mut ep = ExprParser { t: self.t, i: cb, end: ce, no_struct: false };
            match ep.expr() {
                Some(e) => self.eval(&e),
                None => Value::Unknown,
            }
        };
        let pend = std::mem::take(&mut self.pending);
        self.env = saved_env;
        self.pending = pend;
        self.dvar = saved_dvar;
        out
    }

    pub(super) fn bind(&mut self, pat: &[String], v: Value) {
        match (pat, v) {
            ([one], v) => {
                if let Value::Ctl(p) = v {
                    self.pending.insert(one.clone(), *p);
                } else {
                    self.env.insert(one.clone(), v);
                }
            }
            (many, Value::Tuple(vs)) => {
                for (n, v) in many.iter().zip(vs) {
                    self.env.insert(n.clone(), v);
                }
            }
            (many, _) => {
                for n in many {
                    self.env.insert(n.clone(), Value::Unknown);
                }
            }
        }
    }

    /// Парная закрывающая `}` для `{` в позиции `k`.
    pub(super) fn match_brace(&self, k: usize, b: usize) -> usize {
        let mut d = 0;
        let mut m = k;
        while m < b {
            match self.t[m].t {
                Tk::P('{') => d += 1,
                Tk::P('}') => {
                    d -= 1;
                    if d == 0 {
                        return m;
                    }
                }
                _ => {}
            }
            m += 1;
        }
        b
    }

    /// Выполнить операторы блока `[a, b)`.
    pub(super) fn block(&mut self, a: usize, b: usize, depth: usize) {
        let mut i = a;
        while i < b {
            let start = i;
            let first = match &self.t[i].t {
                Tk::Id(s) => s.clone(),
                _ => String::new(),
            };
            let block_stmt = matches!(first.as_str(), "for" | "if" | "while" | "loop" | "match" | "unsafe") || self.t[i].t == Tk::P('{');
            if block_stmt {
                // Первый `{` на нулевой глубине скобок — тело; у if — ещё else-цепочка.
                let mut d = 0;
                let mut k = i;
                while k < b {
                    match self.t[k].t {
                        Tk::P('(') | Tk::P('[') => d += 1,
                        Tk::P(')') | Tk::P(']') => d -= 1,
                        Tk::P('{') if d == 0 => break,
                        _ => {}
                    }
                    k += 1;
                }
                let body_open = k;
                let mut close = self.match_brace(k, b);
                let body = (body_open + 1, close);
                // else { … } / else if … { … }
                while matches!(self.t.get(close + 1).map(|t| &t.t), Some(Tk::Id(s)) if s == "else") {
                    let mut m = close + 2;
                    while m < b && self.t[m].t != Tk::P('{') {
                        m += 1;
                    }
                    close = self.match_brace(m, b);
                }
                let mut end = close + 1;
                if self.t.get(end).map(|t| t.t == Tk::P(';')).unwrap_or(false) {
                    end += 1;
                }
                if first == "for" {
                    self.for_loop(start, body, depth);
                } else if self.dvar.is_some() && self.mentions_add(start, end.min(b)) {
                    self.notes.push("часть элементов добавляется внутри условия — пропущена".into());
                }
                i = end.max(start + 1);
                continue;
            }
            // Обычный оператор — до `;` на нулевой глубине.
            let mut d = 0;
            let mut k = i;
            while k < b {
                match self.t[k].t {
                    Tk::P('(') | Tk::P('[') | Tk::P('{') => d += 1,
                    Tk::P(')') | Tk::P(']') | Tk::P('}') => d -= 1,
                    Tk::P(';') if d == 0 => break,
                    _ => {}
                }
                k += 1;
            }
            self.stmt(start, k.min(b));
            i = k + 1;
        }
    }

    /// Есть ли в диапазоне `dvar.add(`.
    pub(super) fn mentions_add(&self, a: usize, b: usize) -> bool {
        let Some(dv) = &self.dvar else { return false };
        (a..b.saturating_sub(2))
            .any(|k| self.t[k].t == Tk::Id(dv.clone()) && self.t[k + 1].t == Tk::P('.') && self.t[k + 2].t == Tk::Id("add".into()))
    }

    pub(super) fn for_loop(&mut self, start: usize, body: (usize, usize), depth: usize) {
        if depth > 3 {
            return;
        }
        // for ШАБЛОН in ВЫРАЖЕНИЕ {
        let mut k = start + 1;
        let mut pat = Vec::new();
        while k < body.0 - 1 && self.t[k].t != Tk::Id("in".into()) {
            if let Tk::Id(s) = &self.t[k].t {
                if s != "mut" {
                    pat.push(s.clone());
                }
            }
            k += 1;
        }
        let mut ep = ExprParser { t: self.t, i: k + 1, end: body.0 - 1, no_struct: true };
        let Some(e) = ep.expr() else { return };
        let Value::Arr(items) = self.eval(&e) else {
            if self.dvar.is_some() && self.mentions_add(body.0, body.1) {
                self.notes.push("элементы добавляются в цикле по данным программы — пропущены".into());
            }
            return;
        };
        for v in items.into_iter().take(200) {
            self.bind(&pat, v);
            self.block(body.0, body.1, depth + 1);
        }
    }

    /// Обычный оператор `[a, b)` (с `;` в конце или без).
    pub(super) fn stmt(&mut self, a: usize, b: usize) {
        let b = if b > a && self.t[b - 1].t == Tk::P(';') { b - 1 } else { b };
        if a >= b {
            return;
        }
        if !self.src.is_empty() {
            self.cur = self.src[self.t[a].s..self.t[b - 1].e].to_string();
        }
        if self.t[a].t == Tk::Id("let".into()) {
            self.let_stmt(a, b);
            return;
        }
        // Присваивание: X.поле = …, X.поле |= …
        let assign = (a..b).find(|&k| self.t[k].t == Tk::P('=') && !matches!(self.t.get(k + 1).map(|t| &t.t), Some(Tk::P('='))));
        match assign {
            Some(k) => self.assign_stmt(a, k, b),
            None => self.expr_stmt(a, b),
        }
    }

    /// `let ШАБЛОН [: Тип] = ВЫРАЖЕНИЕ` (`[a, b)` без `;`).
    pub(super) fn let_stmt(&mut self, a: usize, b: usize) {
        let mut k = a + 1;
        let mut pat = Vec::new();
        let mut d = 0;
        while k < b {
            match &self.t[k].t {
                Tk::P('(') => d += 1,
                Tk::P(')') => d -= 1,
                Tk::P(':') if d == 0 => {
                    // Тип: пропускаем до `=`.
                    while k < b && self.t[k].t != Tk::P('=') {
                        k += 1;
                    }
                    break;
                }
                Tk::P('=') if d == 0 => break,
                Tk::Id(s) if s != "mut" && s != "ref" => pat.push(s.clone()),
                _ => {}
            }
            k += 1;
        }
        if k >= b {
            return;
        }
        // let f = |a, b| тело — запоминаем замыкание.
        let mut cs = k + 1;
        if self.t[cs].t == Tk::Id("move".into()) {
            cs += 1;
        }
        if cs < b && self.t[cs].t == Tk::P('|') {
            self.closure_def(pat.first(), cs, b);
            return;
        }
        let mut ep = ExprParser { t: self.t, i: k + 1, end: b, no_struct: false };
        let Some(e) = ep.expr() else {
            for n in &pat {
                self.env.insert(n.clone(), Value::Unknown);
                self.pending.remove(n);
            }
            return;
        };
        // Новый диалог?
        if let Expr::Call(f, args) = &e {
            if matches!(&**f, Expr::Path(p) if p.len() >= 2 && p[p.len() - 2] == "Dialog" && (p[p.len() - 1] == "centered" || p[p.len() - 1] == "new"))
            {
                if let Some(var) = pat.first() {
                    self.start_dialog(f, args, var);
                }
                return;
            }
            if matches!(&**f, Expr::Path(p) if p.len() >= 2 && p[p.len() - 2] == "Window" && p[p.len() - 1] == "new") {
                if let Some(var) = pat.first() {
                    self.start_form(f, args, var, FormClass::Window);
                }
                return;
            }
        }
        if let Some((x, var)) = self.as_add(&e).map(|x| (x, pat.first().cloned())) {
            self.add(&x, var);
            return;
        }
        let v = self.eval(&e);
        self.bind(&pat, v);
    }

    /// `let name = |параметры| тело`: запомнить замыкание; `cs` — первая `|`.
    pub(super) fn closure_def(&mut self, name: Option<&String>, cs: usize, b: usize) {
        let mut m = cs + 1;
        let mut params = Vec::new();
        let mut expect_name = true;
        let mut d = 0;
        while m < b && !(self.t[m].t == Tk::P('|') && d == 0) {
            match &self.t[m].t {
                Tk::P('(') | Tk::P('<') | Tk::P('[') => d += 1,
                Tk::P(')') | Tk::P('>') | Tk::P(']') => d -= 1,
                Tk::P(',') if d == 0 => expect_name = true,
                Tk::P(':') if d == 0 => expect_name = false,
                Tk::Id(n) if expect_name && n != "mut" => {
                    params.push(n.clone());
                    expect_name = false;
                }
                _ => {}
            }
            m += 1;
        }
        let body = m + 1;
        if let Some(name) = name {
            if body < b && self.t[body].t == Tk::P('{') {
                let close = self.match_brace(body, b + 1);
                self.closures.insert(name.clone(), (params, body + 1, close, true));
            } else {
                self.closures.insert(name.clone(), (params, body, b, false));
            }
        }
    }

    /// Присваивание `[a, b)` со знаком `=` в позиции `k`.
    pub(super) fn assign_stmt(&mut self, a: usize, k: usize, b: usize) {
        let op = if k > a { self.t[k - 1].t.clone() } else { Tk::P(' ') };
        let lhs: Vec<String> = self.t[a..k].iter().filter_map(|t| if let Tk::Id(s) = &t.t { Some(s.clone()) } else { None }).collect();
        let mut ep = ExprParser { t: self.t, i: k + 1, end: b, no_struct: false };
        let rhs = ep.expr();
        if let (Some(first), Some(rhs)) = (lhs.first(), rhs) {
            let last = lhs.last().map(|s| s.as_str()).unwrap_or("");
            if Some(first) == self.dvar.as_ref() {
                let v = self.eval(&rhs);
                if let Some(f) = self.form.as_mut() {
                    if last == "help_ctx" {
                        f.help_ctx = v.int().unwrap_or(0);
                    } else if last == "options" && op == Tk::P('|') && has_path_end(&rhs, "CENTERED") {
                        f.centered = true;
                    }
                }
            } else if self.pending.contains_key(first) {
                let v = self.eval(&rhs);
                let p = self.pending.get_mut(first).unwrap();
                match last {
                    "value" => p.c.value = v.int().unwrap_or(0),
                    "state" if has_path_end(&rhs, "DISABLED") => p.c.disabled = true,
                    "help_ctx" => p.c.help_ctx = v.int().unwrap_or(0),
                    _ => {}
                }
            } else if lhs.len() == 1 {
                let v = self.eval(&rhs);
                self.env.insert(first.clone(), v);
            }
        }
    }

    /// Оператор-выражение `[a, b)`: добавление в диалог, вызов замыкания,
    /// метод диалога или ещё не добавленного элемента.
    pub(super) fn expr_stmt(&mut self, a: usize, b: usize) {
        let mut ep = ExprParser { t: self.t, i: a, end: b, no_struct: false };
        let Some(e) = ep.expr() else { return };
        if let Some(x) = self.as_add(&e) {
            self.add(&x, None);
            return;
        }
        // Вызов известного замыкания.
        if let Expr::Call(f, args) = &e {
            if let Some(n) = path_name(f).filter(|n| self.closures.contains_key(n)) {
                self.call_closure(&n, args);
                return;
            }
        }
        // `bars.push(d.add(bar))` — добавление внутри другого вызова.
        if let Expr::Method(_, _, args) | Expr::Call(_, args) = &e {
            let inner: Vec<Expr> = args.iter().filter_map(|x| self.as_add(x)).collect();
            if !inner.is_empty() {
                for x in inner {
                    self.add(&x, None);
                }
                return;
            }
        }
        // Диалог передан в свою функцию (`&mut d`) — её элементов мы не видим.
        if let Some(dv) = &self.dvar {
            if self.cur.contains(&format!("&mut {}", dv)) {
                let what: String = self.cur.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(70).collect();
                self.notes.push(format!("диалог передаётся в функцию — её элементы пропущены: {}", what));
            }
        }
        if let Expr::Method(r, m, args) = &e {
            if let Some(v) = path_name(r) {
                if Some(&v) == self.dvar.as_ref() && m == "set_palette" {
                    if let Some(f) = self.form.as_mut() {
                        f.palette = if args.first().map(|x| has_path_end(x, "Blue")).unwrap_or(false) {
                            Pal::Blue
                        } else if args.first().map(|x| has_path_end(x, "Cyan")).unwrap_or(false) {
                            Pal::Cyan
                        } else {
                            Pal::Gray
                        };
                    }
                } else if let Some(mut p) = self.pending.remove(&v) {
                    self.apply(&mut p, m, args);
                    self.pending.insert(v, p);
                }
            }
        }
    }

    /// `dvar.add(x)` → `x`.
    pub(super) fn as_add(&self, e: &Expr) -> Option<Expr> {
        match e {
            Expr::Method(r, m, a) if m == "add" && path_name(r).as_ref() == self.dvar.as_ref() && self.dvar.is_some() => a.first().cloned(),
            _ => None,
        }
    }
}
