//! Константы файла: числа и массивы строк.

use std::collections::HashMap;

use crate::rustlex::{lex, Tk, Tok};

use super::expr::ExprParser;
use super::run::Run;
use super::value::Value;

/// Константы файла: числа и массивы строк (`NAME`, `mod::NAME`).
pub(super) fn file_consts(t: &[Tok]) -> HashMap<String, Value> {
    let mut out = HashMap::new();
    let mut stack: Vec<(String, i32)> = Vec::new();
    let mut depth = 0;
    let mut pending_mod: Option<String> = None;
    let mut i = 0;
    while i < t.len() {
        match &t[i].t {
            Tk::Id(s) if s == "mod" => {
                if let (Some(Tk::Id(n)), Some(Tk::P('{'))) = (t.get(i + 1).map(|x| &x.t), t.get(i + 2).map(|x| &x.t)) {
                    pending_mod = Some(n.clone());
                }
            }
            Tk::P('{') => {
                depth += 1;
                if let Some(n) = pending_mod.take() {
                    stack.push((n, depth));
                }
            }
            Tk::P('}') => {
                if stack.last().map(|(_, d)| *d == depth).unwrap_or(false) {
                    stack.pop();
                }
                depth -= 1;
            }
            Tk::Id(s) if (s == "const" || s == "static") => {
                if let Some(Tk::Id(name)) = t.get(i + 1).map(|x| &x.t) {
                    // До `=`, затем значение до `;`.
                    // `;` внутри типа `[&str; 3]` — не конец объявления.
                    let mut k = i + 2;
                    let mut d = 0;
                    while k < t.len() {
                        match t[k].t {
                            Tk::P('[') | Tk::P('(') => d += 1,
                            Tk::P(']') | Tk::P(')') => d -= 1,
                            Tk::P('=') | Tk::P(';') if d == 0 => break,
                            _ => {}
                        }
                        k += 1;
                    }
                    let mut e = k + 1;
                    let mut d = 0;
                    while e < t.len() {
                        match t[e].t {
                            Tk::P('[') | Tk::P('(') | Tk::P('{') => d += 1,
                            Tk::P(']') | Tk::P(')') | Tk::P('}') => d -= 1,
                            Tk::P(';') if d == 0 => break,
                            _ => {}
                        }
                        e += 1;
                    }
                    if k < t.len() && t[k].t == Tk::P('=') {
                        let mut ep = ExprParser { t, i: k + 1, end: e, no_struct: true };
                        if let Some(x) = ep.expr() {
                            let globals = HashMap::new();
                            let mut r = Run {
                                t,
                                src: "",
                                cur: String::new(),
                                globals: &globals,
                                env: HashMap::new(),
                                dvar: None,
                                form: None,
                                items: vec![],
                                var_idx: HashMap::new(),
                                closures: HashMap::new(),
                                pending: HashMap::new(),
                                notes: vec![],
                                commands: vec![],
                                done: vec![],
                                base_name: String::new(),
                            };
                            let v = r.eval(&x);
                            if !matches!(v, Value::Unknown) {
                                let key = if stack.is_empty() {
                                    name.clone()
                                } else {
                                    format!("{}::{}", stack.iter().map(|s| s.0.clone()).collect::<Vec<_>>().join("::"), name)
                                };
                                out.insert(key, v);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// Числовые константы файла (для команд кнопок в других файлах).
pub fn int_consts(src: &str) -> HashMap<String, i64> {
    file_consts(&lex(src)).into_iter().filter_map(|(k, v)| v.int().map(|n| (k, n))).collect()
}
