//! Выражения подмножества Rust и их разбор (рекурсивный спуск по
//! лексемам): числа, строки, пути, вызовы, методы, массивы, кортежи,
//! макросы `format!`/`vec!`, арифметика и диапазоны.

use crate::rustlex::{Tk, Tok};

#[derive(Clone, Debug)]
pub(super) enum Expr {
    Num(i64),
    Str(String),
    Chr(char),
    Path(Vec<String>),
    Call(Box<Expr>, Vec<Expr>),
    Method(Box<Expr>, String, Vec<Expr>),
    /// Доступ к полю `x.поле`: значение не вычисляется.
    Field,
    Arr(Vec<Expr>),
    Tuple(Vec<Expr>),
    Mac(String, Vec<Expr>),
    Bin(&'static str, Box<Expr>, Box<Expr>),
    Neg(Box<Expr>),
    Range(Box<Expr>, Box<Expr>),
    Unknown,
}

pub(super) struct ExprParser<'a> {
    pub(super) t: &'a [Tok],
    pub(super) i: usize,
    pub(super) end: usize,
    /// Не разбирать `Путь { … }` как литерал структуры (заголовок `for`).
    pub(super) no_struct: bool,
}

impl<'a> ExprParser<'a> {
    pub(super) fn p(&self, c: char) -> bool {
        self.i < self.end && self.t[self.i].t == Tk::P(c)
    }
    pub(super) fn p_at(&self, k: usize, c: char) -> bool {
        k < self.end && self.t[k].t == Tk::P(c)
    }
    pub(super) fn id(&self) -> Option<String> {
        match self.t.get(self.i).filter(|_| self.i < self.end).map(|t| &t.t) {
            Some(Tk::Id(s)) => Some(s.clone()),
            _ => None,
        }
    }

    /// Пропустить сбалансированную скобку, начиная с открывающей.
    pub(super) fn skip_group(&mut self) {
        let (o, c) = match &self.t[self.i].t {
            Tk::P('(') => ('(', ')'),
            Tk::P('[') => ('[', ']'),
            Tk::P('{') => ('{', '}'),
            Tk::P('<') => ('<', '>'),
            _ => {
                self.i += 1;
                return;
            }
        };
        let mut d = 0;
        while self.i < self.end {
            if self.t[self.i].t == Tk::P(o) {
                d += 1;
            } else if self.t[self.i].t == Tk::P(c) {
                d -= 1;
                if d == 0 {
                    self.i += 1;
                    return;
                }
            }
            self.i += 1;
        }
    }

    /// Пропустить до `,` или закрывающей скобки на нулевой глубине.
    pub(super) fn skip_arg(&mut self) {
        let mut d = 0;
        while self.i < self.end {
            match &self.t[self.i].t {
                Tk::P('(') | Tk::P('[') | Tk::P('{') => d += 1,
                Tk::P(')') | Tk::P(']') | Tk::P('}') => {
                    if d == 0 {
                        return;
                    }
                    d -= 1;
                }
                Tk::P(',') if d == 0 => return,
                _ => {}
            }
            self.i += 1;
        }
    }

    /// Список выражений до закрывающей `close` (открывающая уже пройдена).
    pub(super) fn list(&mut self, close: char) -> Vec<Expr> {
        let mut v = Vec::new();
        loop {
            if self.p(close) || self.i >= self.end {
                self.i += 1;
                return v;
            }
            let save = self.i;
            let e = self.expr().unwrap_or(Expr::Unknown);
            if !(self.p(',') || self.p(close)) {
                self.i = save;
                self.skip_arg();
                v.push(Expr::Unknown);
            } else {
                v.push(e);
            }
            if self.p(',') {
                self.i += 1;
            }
        }
    }

    pub(super) fn expr(&mut self) -> Option<Expr> {
        let a = self.bitor()?;
        if self.p('.') && self.p_at(self.i + 1, '.') {
            self.i += 2;
            if self.p('=') {
                self.i += 1;
            }
            let b = self.bitor()?;
            return Some(Expr::Range(Box::new(a), Box::new(b)));
        }
        Some(a)
    }

    pub(super) fn bitor(&mut self) -> Option<Expr> {
        let mut a = self.shift()?;
        while self.p('|') && !self.p_at(self.i + 1, '|') {
            self.i += 1;
            let b = self.shift()?;
            a = Expr::Bin("|", Box::new(a), Box::new(b));
        }
        Some(a)
    }

    pub(super) fn shift(&mut self) -> Option<Expr> {
        let mut a = self.add()?;
        loop {
            let op = if self.p('<') && self.p_at(self.i + 1, '<') {
                "<<"
            } else if self.p('>') && self.p_at(self.i + 1, '>') {
                ">>"
            } else {
                break;
            };
            self.i += 2;
            let b = self.add()?;
            a = Expr::Bin(op, Box::new(a), Box::new(b));
        }
        Some(a)
    }

    pub(super) fn add(&mut self) -> Option<Expr> {
        let mut a = self.mul()?;
        while (self.p('+') || self.p('-')) && !self.p_at(self.i + 1, '=') {
            let op = if self.p('+') { "+" } else { "-" };
            self.i += 1;
            let b = self.mul()?;
            a = Expr::Bin(op, Box::new(a), Box::new(b));
        }
        Some(a)
    }

    pub(super) fn mul(&mut self) -> Option<Expr> {
        let mut a = self.cast()?;
        while (self.p('*') || self.p('/') || self.p('%')) && !self.p_at(self.i + 1, '=') {
            let op = if self.p('*') {
                "*"
            } else if self.p('/') {
                "/"
            } else {
                "%"
            };
            self.i += 1;
            let b = self.cast()?;
            a = Expr::Bin(op, Box::new(a), Box::new(b));
        }
        Some(a)
    }

    pub(super) fn cast(&mut self) -> Option<Expr> {
        let a = self.unary()?;
        while self.id().as_deref() == Some("as") {
            self.i += 1;
            // Тип: путь из идентификаторов.
            while self.id().is_some() {
                self.i += 1;
                if self.p(':') && self.p_at(self.i + 1, ':') {
                    self.i += 2;
                } else {
                    break;
                }
            }
        }
        Some(a)
    }

    pub(super) fn unary(&mut self) -> Option<Expr> {
        if self.p('-') {
            self.i += 1;
            return Some(Expr::Neg(Box::new(self.unary()?)));
        }
        if self.p('&') || self.p('*') || self.p('!') {
            self.i += 1;
            if self.id().as_deref() == Some("mut") {
                self.i += 1;
            }
            return self.unary();
        }
        self.postfix()
    }

    pub(super) fn postfix(&mut self) -> Option<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.p('(') {
                self.i += 1;
                let a = self.list(')');
                e = Expr::Call(Box::new(e), a);
            } else if self.p('.') && !self.p_at(self.i + 1, '.') {
                self.i += 1;
                match self.t.get(self.i).map(|t| t.t.clone()) {
                    Some(Tk::Id(name)) => {
                        self.i += 1;
                        // Турбо-рыба ::<…>
                        if self.p(':') && self.p_at(self.i + 1, ':') && self.p_at(self.i + 2, '<') {
                            self.i += 2;
                            self.skip_group();
                        }
                        if self.p('(') {
                            self.i += 1;
                            let a = self.list(')');
                            e = Expr::Method(Box::new(e), name, a);
                        } else {
                            e = Expr::Field;
                        }
                    }
                    Some(Tk::Num(_)) => {
                        self.i += 1;
                        e = Expr::Field;
                    }
                    _ => return None,
                }
            } else if self.p('[') {
                self.skip_group();
                e = Expr::Unknown;
            } else if self.p('?') {
                self.i += 1;
            } else {
                return Some(e);
            }
        }
    }

    pub(super) fn primary(&mut self) -> Option<Expr> {
        if self.i >= self.end {
            return None;
        }
        match self.t[self.i].t.clone() {
            Tk::Num(n) => {
                self.i += 1;
                let t: String = n.chars().filter(|&c| c != '_').collect();
                let t = ["usize", "isize", "u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64"]
                    .iter()
                    .find_map(|s| t.strip_suffix(s).map(|x| x.to_string()))
                    .unwrap_or(t);
                Some(t.parse::<i64>().map(Expr::Num).unwrap_or(Expr::Unknown))
            }
            Tk::Str(s) => {
                self.i += 1;
                Some(Expr::Str(s))
            }
            Tk::Chr(c) => {
                self.i += 1;
                Some(Expr::Chr(c))
            }
            Tk::P('(') => {
                self.i += 1;
                let v = self.list(')');
                Some(if v.len() == 1 { v.into_iter().next().unwrap() } else { Expr::Tuple(v) })
            }
            Tk::P('[') => {
                // [x; n] — повтор: не вычисляем.
                let save = self.i;
                self.i += 1;
                let v = self.list(']');
                if v.iter().any(|e| matches!(e, Expr::Unknown)) && self.t[save..self.i].iter().any(|t| t.t == Tk::P(';')) {
                    return Some(Expr::Unknown);
                }
                Some(Expr::Arr(v))
            }
            Tk::P('|') => {
                // Замыкание: параметры, затем тело.
                self.i += 1;
                while self.i < self.end && !self.p('|') {
                    self.i += 1;
                }
                self.i += 1;
                if self.p('{') {
                    self.skip_group();
                } else {
                    let _ = self.expr();
                }
                Some(Expr::Unknown)
            }
            Tk::Id(w) if w == "move" => {
                self.i += 1;
                self.primary()
            }
            Tk::Id(w) if w == "if" || w == "match" || w == "loop" || w == "while" || w == "unsafe" => None,
            Tk::Id(_) => {
                let mut p = Vec::new();
                while let Some(s) = self.id() {
                    p.push(s);
                    self.i += 1;
                    if self.p(':') && self.p_at(self.i + 1, ':') {
                        self.i += 2;
                        if self.p('<') {
                            self.skip_group();
                            if self.p(':') && self.p_at(self.i + 1, ':') {
                                self.i += 2;
                            }
                        }
                    } else {
                        break;
                    }
                }
                if self.p('!') && !self.p_at(self.i + 1, '=') {
                    self.i += 1;
                    let close = if self.p('(') {
                        ')'
                    } else if self.p('[') {
                        ']'
                    } else if self.p('{') {
                        '}'
                    } else {
                        return None;
                    };
                    self.i += 1;
                    let a = self.list(close);
                    return Some(Expr::Mac(p.last().cloned().unwrap_or_default(), a));
                }
                if self.p('{') && !self.no_struct && p.first().map(|s| s.chars().next().unwrap_or('a').is_uppercase()).unwrap_or(false) {
                    self.skip_group();
                    return Some(Expr::Unknown);
                }
                Some(Expr::Path(p))
            }
            _ => None,
        }
    }
}
