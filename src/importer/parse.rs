//! Разбор выражений меню и строки состояния: цепочки `Menu::new()…`,
//! `StatusItem::new(…)`, клавиши `kb::…`, константы команд.

use std::collections::{HashMap, HashSet};

use tvision::{Key, KeyEvent, Mods};

use crate::keys::key_text;
use crate::model::{MenuNode, BUILTIN_COMMANDS};
use crate::rustlex::{parse_int, Tk, Tok};

#[derive(Clone, Debug)]
pub(super) enum Arg {
    Str(String),
    Num(i64),
    Chr(char),
    /// Путь: `cm::OK`, `CM_ABOUT`, `hc::S_ABOUT`.
    Path(Vec<String>),
    Key(KeyEvent),
    KeyCode(Key),
    Mods(Mods),
    /// Меню и имена переменных-меню, которые в нём использованы.
    Menu(Vec<MenuNode>, Vec<String>),
}

/// Константа `const ИМЯ: тип = число;`.
#[derive(Clone, Debug)]
pub(super) struct ConstDef {
    pub(super) value: i64,
    /// На верхнем уровне файла (не в модуле).
    pub(super) top: bool,
    /// Байтовый диапазон строк объявления (вместе с документацией).
    pub(super) span: (usize, usize),
    pub(super) doc: String,
}

pub(super) struct Parser<'a> {
    pub(super) t: &'a [Tok],
    pub(super) consts: HashMap<String, ConstDef>,
    pub(super) menus: HashMap<String, (Vec<MenuNode>, (usize, usize))>,
    /// Команды, на которые ссылаются разобранные меню и строка состояния.
    pub(super) used: HashSet<String>,
}

impl<'a> Parser<'a> {
    pub(super) fn is_p(&self, i: usize, c: char) -> bool {
        matches!(self.t.get(i).map(|t| &t.t), Some(Tk::P(x)) if *x == c)
    }

    pub(super) fn id(&self, i: usize) -> Option<&str> {
        match self.t.get(i).map(|t| &t.t) {
            Some(Tk::Id(s)) => Some(s),
            _ => None,
        }
    }

    /// `a::b::c` с позиции `i`.
    pub(super) fn path(&self, mut i: usize) -> (Vec<String>, usize) {
        let mut v = Vec::new();
        while let Some(s) = self.id(i) {
            v.push(s.to_string());
            i += 1;
            if self.is_p(i, ':') && self.is_p(i + 1, ':') {
                i += 2;
            } else {
                break;
            }
        }
        (v, i)
    }

    /// Аргументы в скобках с позиции `(`.
    pub(super) fn args(&self, mut i: usize) -> Option<(Vec<Arg>, usize)> {
        if !self.is_p(i, '(') {
            return None;
        }
        i += 1;
        let mut v = Vec::new();
        if self.is_p(i, ')') {
            return Some((v, i + 1));
        }
        loop {
            let (a, j) = self.expr(i)?;
            v.push(a);
            i = j;
            if self.is_p(i, ',') {
                i += 1;
                if self.is_p(i, ')') {
                    return Some((v, i + 1));
                }
            } else if self.is_p(i, ')') {
                return Some((v, i + 1));
            } else {
                return None;
            }
        }
    }

    pub(super) fn expr(&self, i: usize) -> Option<(Arg, usize)> {
        let tok = self.t.get(i)?;
        match &tok.t {
            Tk::Str(s) => Some((Arg::Str(s.clone()), i + 1)),
            Tk::Num(s) => Some((Arg::Num(parse_int(s)?), i + 1)),
            Tk::Chr(c) => Some((Arg::Chr(*c), i + 1)),
            Tk::P('&') => self.expr(i + 1),
            Tk::Id(_) => {
                let (p, j) = self.path(i);
                let ps: Vec<&str> = p.iter().map(|s| s.as_str()).collect();
                match ps.as_slice() {
                    ["Menu", "new"] => {
                        let (_, j) = self.args(j).filter(|(a, _)| a.is_empty())?;
                        self.chain(Vec::new(), Vec::new(), j)
                    }
                    [var] if self.menus.contains_key(*var) && !self.is_p(j, '(') => {
                        let m = self.menus[*var].0.clone();
                        self.chain(m, vec![var.to_string()], j)
                    }
                    ["kb", name] if !self.is_p(j, '(') => Some((Arg::Key(kb_const(name)?), j)),
                    ["kb", f] => {
                        let (a, j) = self.args(j)?;
                        Some((Arg::Key(kb_fn(f, &a)?), j))
                    }
                    ["KeyEvent", "new"] => {
                        let (a, j) = self.args(j)?;
                        match a.as_slice() {
                            [Arg::KeyCode(k), Arg::Mods(m)] => Some((Arg::Key(KeyEvent::new(*k, *m)), j)),
                            _ => None,
                        }
                    }
                    ["Key", "Char"] | ["Key", "F"] => {
                        let (a, j) = self.args(j)?;
                        match (ps[1], a.as_slice()) {
                            ("Char", [Arg::Chr(c)]) => Some((Arg::KeyCode(Key::Char(*c)), j)),
                            ("F", [Arg::Num(n)]) => Some((Arg::KeyCode(Key::F(*n as u8)), j)),
                            _ => None,
                        }
                    }
                    ["Key", k] => Some((Arg::KeyCode(key_by_name(k)?), j)),
                    ["Mods", m] => Some((Arg::Mods(mods_by_name(m)?), j)),
                    _ if self.is_p(j, '(') || self.is_p(j, '!') => None,
                    _ => Some((Arg::Path(p), j)),
                }
            }
            _ => None,
        }
    }

    /// Номер команды по пути; запоминает использованные свои команды.
    pub(super) fn command(&self, a: &Arg, used: &mut Vec<String>) -> Option<String> {
        match a {
            Arg::Num(n) => Some(n.to_string()),
            Arg::Path(p) if p.len() == 2 && p[0] == "cm" => {
                let name = format!("cm::{}", p[1]);
                BUILTIN_COMMANDS.iter().any(|(b, _, _)| *b == name).then_some(name)
            }
            Arg::Path(p) if p.len() == 1 => {
                let c = self.consts.get(&p[0])?;
                if !c.top || !(0..=u16::MAX as i64).contains(&c.value) {
                    return None;
                }
                used.push(p[0].clone());
                Some(p[0].clone())
            }
            _ => None,
        }
    }

    fn help(&self, a: &Arg) -> Option<i64> {
        match a {
            Arg::Num(n) => Some(*n),
            Arg::Path(p) => self.consts.get(&p.join("::")).map(|c| c.value),
            _ => None,
        }
    }

    /// Методы цепочки `.item(…).submenu(…)…` после начального меню.
    fn chain(&self, mut m: Vec<MenuNode>, mut vars: Vec<String>, mut i: usize) -> Option<(Arg, usize)> {
        let mut used = Vec::new();
        while self.is_p(i, '.') {
            let name = self.id(i + 1)?.to_string();
            let (a, j) = self.args(i + 2)?;
            match (name.as_str(), a.as_slice()) {
                ("item", [Arg::Str(t), c]) => {
                    let command = self.command(c, &mut used)?;
                    m.push(MenuNode::Item { title: t.clone(), command, key: String::new(), help: 0 });
                }
                ("item_key", [Arg::Str(t), c, Arg::Key(k), Arg::Str(param)]) => {
                    let command = self.command(c, &mut used)?;
                    m.push(MenuNode::Item { title: t.clone(), command, key: key_text(k, param), help: 0 });
                }
                ("separator", []) => m.push(MenuNode::Separator),
                ("submenu", [Arg::Str(t), Arg::Menu(children, v)]) => {
                    vars.extend(v.iter().cloned());
                    m.push(MenuNode::Sub { title: t.clone(), key: String::new(), help: 0, children: children.clone() });
                }
                ("submenu_key", [Arg::Str(t), Arg::Key(k), Arg::Menu(children, v)]) => {
                    vars.extend(v.iter().cloned());
                    m.push(MenuNode::Sub { title: t.clone(), key: key_text(k, ""), help: 0, children: children.clone() });
                }
                ("help", [h]) => {
                    let h = self.help(h)?;
                    match m.last_mut()? {
                        MenuNode::Item { help, .. } | MenuNode::Sub { help, .. } => *help = h,
                        MenuNode::Separator => {}
                    }
                }
                _ => return None,
            }
            i = j;
        }
        // Команды вложенных меню уже учтены при их разборе (`used` общий не нужен:
        // все команды берутся из итогового дерева).
        let _ = used;
        Some((Arg::Menu(m, vars), i))
    }
}

fn key_by_name(n: &str) -> Option<Key> {
    Some(match n {
        "Enter" => Key::Enter,
        "Esc" => Key::Esc,
        "Tab" => Key::Tab,
        "BackTab" => Key::BackTab,
        "Backspace" => Key::Backspace,
        "Up" => Key::Up,
        "Down" => Key::Down,
        "Left" => Key::Left,
        "Right" => Key::Right,
        "Home" => Key::Home,
        "End" => Key::End,
        "PgUp" => Key::PgUp,
        "PgDn" => Key::PgDn,
        "Ins" => Key::Ins,
        "Del" => Key::Del,
        _ => return None,
    })
}

fn mods_by_name(n: &str) -> Option<Mods> {
    Some(match n {
        "NONE" => Mods::NONE,
        "SHIFT" => Mods::SHIFT,
        "CTRL" => Mods::CTRL,
        "ALT" => Mods::ALT,
        "CTRL_SHIFT" => Mods::CTRL_SHIFT,
        _ => return None,
    })
}

/// Константы `kb::…`.
fn kb_const(n: &str) -> Option<KeyEvent> {
    use tvision::kb;
    Some(match n {
        "ENTER" => kb::ENTER,
        "ESC" => kb::ESC,
        "TAB" => kb::TAB,
        "SHIFT_TAB" => kb::SHIFT_TAB,
        "F1" => kb::F1,
        "F2" => kb::F2,
        "F3" => kb::F3,
        "F5" => kb::F5,
        "F6" => kb::F6,
        "F10" => kb::F10,
        "ALT_X" => kb::ALT_X,
        "ALT_F3" => kb::ALT_F3,
        "CTRL_F5" => kb::CTRL_F5,
        "SHIFT_F6" => kb::SHIFT_F6,
        _ => return None,
    })
}

/// Функции `kb::f(3)`, `kb::alt('X')`…
fn kb_fn(f: &str, a: &[Arg]) -> Option<KeyEvent> {
    use tvision::kb;
    Some(match (f, a) {
        ("f", [Arg::Num(n)]) => kb::f(*n as u8),
        ("alt_f", [Arg::Num(n)]) => kb::alt_f(*n as u8),
        ("ctrl_f", [Arg::Num(n)]) => kb::ctrl_f(*n as u8),
        ("shift_f", [Arg::Num(n)]) => kb::shift_f(*n as u8),
        ("alt", [Arg::Chr(c)]) => kb::alt(*c),
        ("ctrl", [Arg::Chr(c)]) => kb::ctrl(*c),
        ("key", [Arg::KeyCode(k)]) => kb::key(*k),
        _ => return None,
    })
}

/// Команды, на которые ссылается дерево меню.
pub(super) fn menu_commands(m: &[MenuNode], out: &mut Vec<String>) {
    for it in m {
        match it {
            MenuNode::Item { command, .. } => out.push(command.clone()),
            MenuNode::Sub { children, .. } => menu_commands(children, out),
            MenuNode::Separator => {}
        }
    }
}

pub(super) fn count_nodes(m: &[MenuNode]) -> usize {
    m.iter()
        .map(|n| match n {
            MenuNode::Sub { children, .. } => 1 + count_nodes(children),
            _ => 1,
        })
        .sum()
}
