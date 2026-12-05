//! Значения интерпретатора и элементы, которые ещё не добавлены в диалог.

use crate::model::Control;

use super::expr::Expr;

/// Элемент, который ещё не добавлен в диалог (или уже добавлен — в списке).
#[derive(Clone, Debug)]
pub(super) struct PendingControl {
    pub(super) c: Control,
    /// Переменная полосы прокрутки (`Some(sb)`).
    pub(super) sb: Option<String>,
    /// Метка: переменная связанного элемента.
    pub(super) link: Option<String>,
    /// Combo / History: переменная строки ввода.
    pub(super) target: Option<String>,
    /// Для History — номер списка.
    pub(super) hist: i64,
    /// Номера элементов, на которые ссылаются `sb`, `link`, `target`
    /// (разрешаются при добавлении: в цикле переменная переприсваивается).
    pub(super) sb_i: Option<usize>,
    pub(super) link_i: Option<usize>,
    pub(super) target_i: Option<usize>,
}

impl PendingControl {
    pub(super) fn new(c: Control) -> Self {
        PendingControl { c, sb: None, link: None, target: None, hist: 0, sb_i: None, link_i: None, target_i: None }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Value {
    Int(i64),
    Str(String),
    Arr(Vec<Value>),
    Tuple(Vec<Value>),
    Rect(i32, i32, i32, i32),
    Ctl(Box<PendingControl>),
    /// Модель таблицы с известными заголовками.
    Model(Vec<String>),
    /// Столбец таблицы: ширина и заголовок.
    Col(i32, Option<String>),
    /// Не вычисляется.
    Unknown,
}

impl Value {
    pub(super) fn int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }
    pub(super) fn str(&self) -> Option<String> {
        match self {
            Value::Str(s) => Some(s.clone()),
            _ => None,
        }
    }
}

pub(super) fn path_name(e: &Expr) -> Option<String> {
    match e {
        Expr::Path(p) if p.len() == 1 => Some(p[0].clone()),
        _ => None,
    }
}

/// Выражение без хвостовых `.unwrap()`, `.unwrap_or_else(…)`, `.expect(…)`.
pub(super) fn strip_unwraps(e: &Expr) -> &Expr {
    match e {
        Expr::Method(r, m, _) if m.starts_with("unwrap") || m == "expect" => strip_unwraps(r),
        _ => e,
    }
}

/// `Some(x)` → имя `x`.
pub(super) fn some_var(e: &Expr) -> Option<String> {
    match e {
        Expr::Call(f, a) if matches!(&**f, Expr::Path(p) if p.len() == 1 && p[0] == "Some") => a.first().and_then(path_name),
        _ => None,
    }
}

/// Есть ли в выражении путь, кончающийся на `name` (например, `bf::DEFAULT`).
pub(super) fn has_path_end(e: &Expr, name: &str) -> bool {
    match e {
        Expr::Path(p) => p.last().map(|s| s == name).unwrap_or(false),
        Expr::Bin(_, a, b) => has_path_end(a, name) || has_path_end(b, name),
        _ => false,
    }
}

pub(super) fn to_snake(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}
