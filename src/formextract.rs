//! Извлечение форм из кода: диалоги, собранные в программе вызовами
//! `Dialog::centered(…)` / `Dialog::new(…)`, `Window::new(…)` и `d.add(…)`, превращаются в
//! формы TV Studio (`forms/*.tvf`).
//!
//! Внутри — маленький интерпретатор подмножества Rust: выражения
//! (арифметика, строки, массивы, `format!`, `vec!`, цепочки методов),
//! `let` с деструктуризацией и циклы `for … in …iter().enumerate()` /
//! `a..b` раскрываются, так что вычисляемые координаты тоже понимаются.
//! Известные виджеты tvision-rs становятся элементами формы; свои виджеты
//! программы, элементы внутри условий и всё, что не вычисляется,
//! попадают в отчёт.
//!
//! Код программы при этом не меняется — формы получаются «рядом» с ним:
//! их можно открыть в дизайнере, проверить (Shift+F9) и, если нужно,
//! перевести код на сгенерированные `forms::…::build()`.

use std::collections::HashMap;

use crate::rustlex::{lex, Tk, Tok};

mod consts;
mod dialog;
mod expr;
mod project;
mod run;
mod value;
mod widgets;

pub use consts::int_consts;
pub use project::{extract_into_project, FormsReport};
pub use run::Extracted;

use consts::file_consts;
use run::Run;
use value::{to_snake, Value};

/// Начало замечания о нераспознанном элементе.
const UNRECOGNIZED: &str = "не распознан (свой виджет или вычисляемые координаты): ";

/// Имя формы по окружению диалога: функция, а для `new`/`run`… — тип `impl`.
fn context_name(t: &[Tok], at: usize) -> String {
    let mut fname = None;
    let mut impl_name = None;
    for k in (0..at).rev() {
        if fname.is_none() && t[k].t == Tk::Id("fn".into()) {
            if let Some(Tk::Id(n)) = t.get(k + 1).map(|x| &x.t) {
                fname = Some(n.clone());
            }
        }
        if t[k].t == Tk::Id("impl".into()) {
            // impl Тип / impl Типаж for Тип
            let mut m = k + 1;
            let mut last = None;
            while m < at && t[m].t != Tk::P('{') {
                if let Tk::Id(n) = &t[m].t {
                    last = Some(n.clone());
                }
                m += 1;
            }
            impl_name = last;
            break;
        }
    }
    let generic = ["new", "build", "run", "main", "handle_event", "default", "show", "exec", "open"];
    match (fname, impl_name) {
        (Some(f), Some(i)) if generic.contains(&f.as_str()) => to_snake(&i),
        (Some(f), _) if !generic.contains(&f.as_str()) => f,
        (_, Some(i)) => to_snake(&i),
        (Some(f), None) => f,
        _ => "dialog".into(),
    }
}

/// Найти диалоги в исходнике. `globals` — константы других файлов
/// программы (например, главного), чтобы понимать команды кнопок.
pub fn extract(src: &str, extra_consts: &HashMap<String, i64>) -> Vec<Extracted> {
    let t = lex(src);
    let mut globals = file_consts(&t);
    for (k, v) in extra_consts {
        globals.entry(k.clone()).or_insert(Value::Int(*v));
    }
    // Тесты не смотрим: диалоги там собираются для проверок.
    let test_start = src.find("#[cfg(test)]").unwrap_or(usize::MAX);
    let mut out = Vec::new();
    let mut seen_blocks = Vec::new();
    for i in 0..t.len() {
        if t[i].s >= test_start {
            break;
        }
        let dialog_ctor = t[i].t == Tk::Id("Dialog".into())
            && t.get(i + 1).map(|x| x.t == Tk::P(':')).unwrap_or(false)
            && matches!(t.get(i + 3).map(|x| &x.t), Some(Tk::Id(s)) if s == "centered" || s == "new");
        let window_ctor = t[i].t == Tk::Id("Window".into())
            && t.get(i + 1).map(|x| x.t == Tk::P(':')).unwrap_or(false)
            && matches!(t.get(i + 3).map(|x| &x.t), Some(Tk::Id(s)) if s == "new");
        if !(dialog_ctor || window_ctor) {
            continue;
        }
        // Охватывающий блок `{ … }`.
        let mut d = 0;
        let mut open = None;
        for k in (0..i).rev() {
            match t[k].t {
                Tk::P('}') => d += 1,
                Tk::P('{') => {
                    if d == 0 {
                        open = Some(k);
                        break;
                    }
                    d -= 1;
                }
                _ => {}
            }
        }
        let Some(open) = open else { continue };
        if seen_blocks.contains(&open) {
            continue;
        }
        seen_blocks.push(open);
        let mut d = 0;
        let mut close = t.len();
        for (k, tok) in t.iter().enumerate().skip(open) {
            match tok.t {
                Tk::P('{') => d += 1,
                Tk::P('}') => {
                    d -= 1;
                    if d == 0 {
                        close = k;
                        break;
                    }
                }
                _ => {}
            }
        }
        let mut r = Run {
            t: &t,
            src,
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
            base_name: context_name(&t, i),
        };
        r.block(open + 1, close, 0);
        r.finish();
        out.extend(r.done.into_iter().filter(|x| !x.form.controls.is_empty()));
    }
    out
}

#[cfg(test)]
mod tests;
