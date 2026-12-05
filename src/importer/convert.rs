//! Преобразование исходника: меню, строка состояния и константы команд
//! переносятся в модель, а в коде заменяются вызовами `ui::…`.

use std::collections::{HashMap, HashSet};

use crate::keys::key_name;
use crate::model::{Action, AppModel, CommandDef, MenuNode, StatusEntry};
use crate::rustlex::{lex, parse_int, Tk, Tok};

use super::parse::{count_nodes, menu_commands, Arg, ConstDef, Parser};

/// Отчёт об импорте.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub menu: bool,
    pub status: bool,
    pub commands: Vec<String>,
    pub notes: Vec<String>,
    pub files: Vec<String>,
    /// Были ли в программе строка меню и строка состояния.
    pub had_menu: bool,
    pub had_status: bool,
}

impl Report {
    pub fn summary(&self) -> String {
        let mut s = format!(
            "меню: {}; строка состояния: {}; команд в модели: {}",
            if self.menu {
                "в модели"
            } else if self.had_menu {
                "осталось в коде"
            } else {
                "нет"
            },
            if self.status {
                "в модели"
            } else if self.had_status {
                "осталась в коде"
            } else {
                "нет"
            },
            self.commands.len()
        );
        for n in &self.notes {
            s.push_str("\n  ");
            s.push_str(n);
        }
        s
    }
}

/// Номер строки начала, начало строки и конец строки (с переводом строки)
/// для байтового смещения.
fn line_bounds(src: &str, pos: usize) -> (usize, usize) {
    let start = src[..pos].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let end = src[pos..].find('\n').map(|i| pos + i + 1).unwrap_or(src.len());
    (start, end)
}

/// Перенести меню, строку состояния и команды программы в модель.
/// Возвращает новый текст `main.rs`, модель и отчёт.
pub fn convert_source(src: &str, title: &str) -> (String, AppModel, Report) {
    let toks = lex(src);
    let mut report = Report { had_menu: src.contains(".submenu"), had_status: src.contains("StatusDef::"), ..Default::default() };
    let in_mod = module_paths(&toks);
    let in_tests = |i: usize| in_mod.get(i).map(|m| m.iter().any(|n| n == "tests")).unwrap_or(false);
    let brace = brace_depths(&toks);
    let consts = const_defs(src, &toks, &in_mod, &brace);
    let mut p = Parser { t: &toks, consts, menus: HashMap::new(), used: HashSet::new() };
    menu_vars(&mut p, src);

    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut model = AppModel {
        title: title.into(),
        menu: Vec::new(),
        status: Vec::new(),
        commands: Vec::new(),
        russian: src.contains("Language::Ru"),
        startup_form: String::new(),
    };

    // --- Главное меню ---
    if let Some((s, e, m, vars)) = main_menu(&p, &in_tests) {
        edits.push((s, e, "ui::menu_bar()".into()));
        for v in vars {
            if let Some((_, (ls, le))) = p.menus.get(&v) {
                edits.push((*ls, *le, String::new()));
            }
        }
        let mut cmds = Vec::new();
        menu_commands(&m, &mut cmds);
        p.used.extend(cmds.into_iter().filter(|c| !c.starts_with("cm::") && c.parse::<u16>().is_err()));
        model.menu = m;
        report.menu = true;
    } else if src.contains("Menu::new()") && src.contains(".submenu") {
        report.notes.push("строка меню собирается не одной цепочкой (функции, циклы) — оставлена в коде".into());
    }

    // --- Строка состояния ---
    match status_line(&p, &in_tests) {
        StatusFound::List { start, end, items, used } => {
            edits.push((start, end, "ui::status_line()".into()));
            p.used.extend(used);
            model.status = items;
            report.status = true;
        }
        StatusFound::Ranges => report.notes.push("строка состояния из нескольких StatusDef::range — оставлена в коде".into()),
        StatusFound::None if src.contains("StatusDef") => {
            report.notes.push("строка состояния записана не списком StatusItem::new — оставлена в коде".into())
        }
        StatusFound::None => {}
    }

    // --- Команды: константы, на которые ссылаются меню и строка состояния ---
    let mut used: Vec<String> = p.used.iter().cloned().collect();
    used.sort_by_key(|n| (p.consts.get(n).map(|c| c.value).unwrap_or(0), n.clone()));
    for name in &used {
        if let Some(c) = p.consts.get(name) {
            model.commands.push(CommandDef { name: name.clone(), value: c.value as u16, action: Action::None, comment: c.doc.clone() });
            edits.push((c.span.0, c.span.1, String::new()));
        }
    }
    report.commands = used.clone();

    // --- Подключение модуля ui ---
    if report.menu || report.status {
        let at = ui_mod_position(src, &toks, &brace, &in_mod);
        let mut text = String::from("\n// Меню, строка состояния и команды — из модели проекта (ui.rs генерирует TV Studio).\nmod ui;\n");
        if !used.is_empty() {
            text.push_str("#[allow(unused_imports)]\nuse ui::cmd::*;\n");
        }
        edits.push((at, at, text));
    }

    (apply_edits(src, edits), model, report)
}

/// Для каждой лексемы — стек модулей `mod имя { … }`, внутри которых она стоит.
fn module_paths(toks: &[Tok]) -> Vec<Vec<String>> {
    let mut in_mod: Vec<Vec<String>> = Vec::with_capacity(toks.len());
    let mut stack: Vec<(String, i32)> = Vec::new();
    let mut depth = 0;
    let mut pending: Option<String> = None;
    for (i, t) in toks.iter().enumerate() {
        match &t.t {
            Tk::Id(s) if s == "mod" => {
                if let Some(Tk::Id(name)) = toks.get(i + 1).map(|x| &x.t) {
                    if matches!(toks.get(i + 2).map(|x| &x.t), Some(Tk::P('{'))) {
                        pending = Some(name.clone());
                    }
                }
            }
            Tk::P('{') => {
                depth += 1;
                if let Some(n) = pending.take() {
                    stack.push((n, depth));
                }
            }
            Tk::P('}') => {
                if stack.last().map(|(_, d)| *d == depth).unwrap_or(false) {
                    stack.pop();
                }
                depth -= 1;
            }
            _ => {}
        }
        in_mod.push(stack.iter().map(|(n, _)| n.clone()).collect());
    }
    in_mod
}

/// Глубина фигурных скобок у каждой лексемы (для «верхнего уровня»).
fn brace_depths(toks: &[Tok]) -> Vec<i32> {
    let mut brace = Vec::with_capacity(toks.len());
    let mut d = 0;
    for t in toks {
        if t.t == Tk::P('}') {
            d -= 1;
        }
        brace.push(d);
        if t.t == Tk::P('{') {
            d += 1;
        }
    }
    brace
}

/// Константы `const ИМЯ: тип = число;` (ключ — путь с модулями).
fn const_defs(src: &str, toks: &[Tok], in_mod: &[Vec<String>], brace: &[i32]) -> HashMap<String, ConstDef> {
    let mut consts: HashMap<String, ConstDef> = HashMap::new();
    for i in 0..toks.len() {
        if toks[i].t != Tk::Id("const".into()) {
            continue;
        }
        let (Some(Tk::Id(name)), Some(Tk::P(':')), Some(Tk::Id(_ty)), Some(Tk::P('=')), Some(Tk::Num(v)), Some(Tk::P(';'))) = (
            toks.get(i + 1).map(|t| &t.t),
            toks.get(i + 2).map(|t| &t.t),
            toks.get(i + 3).map(|t| &t.t),
            toks.get(i + 4).map(|t| &t.t),
            toks.get(i + 5).map(|t| &t.t),
            toks.get(i + 6).map(|t| &t.t),
        ) else {
            continue;
        };
        let Some(value) = parse_int(v) else { continue };
        let mods = &in_mod[i];
        let key = if mods.is_empty() { name.clone() } else { format!("{}::{}", mods.join("::"), name) };
        let pub_before = i > 0 && toks[i - 1].t == Tk::Id("pub".into());
        let start_tok = if pub_before { i - 1 } else { i };
        let (mut ls, le) = line_bounds(src, toks[start_tok].s);
        let le = line_bounds(src, toks[i + 6].s).1.max(le);
        // Документация над константой.
        let mut doc = Vec::new();
        while ls > 0 {
            let (ps, _) = line_bounds(src, ls - 1);
            let line = src[ps..ls].trim();
            if let Some(d) = line.strip_prefix("///") {
                doc.insert(0, d.trim().to_string());
                ls = ps;
            } else {
                break;
            }
        }
        let top = mods.is_empty() && brace[i] == 0;
        consts.insert(key, ConstDef { value, top, span: (ls, le), doc: doc.join(" ") });
    }
    consts
}

/// Переменные-меню `let x = Menu::new()…;` (по порядку, с затенением).
fn menu_vars(p: &mut Parser, src: &str) {
    let toks = p.t;
    let mut i = 0;
    while i < toks.len() {
        if toks[i].t == Tk::Id("let".into()) {
            let mut j = i + 1;
            if p.id(j) == Some("mut") {
                j += 1;
            }
            if let (Some(name), true) = (p.id(j).map(|s| s.to_string()), p.is_p(j + 1, '=')) {
                match p.expr(j + 2) {
                    Some((Arg::Menu(m, _), k)) if p.is_p(k, ';') => {
                        let (ls, _) = line_bounds(src, toks[i].s);
                        let (_, le) = line_bounds(src, toks[k].s);
                        p.menus.insert(name, (m, (ls, le)));
                    }
                    _ => {
                        p.menus.remove(&name);
                    }
                }
            }
        }
        i += 1;
    }
}

/// Главное меню: самая большая цепочка `Menu::new()…` с подменю вне тестов.
/// Начало и конец в исходнике, меню и использованные переменные-меню.
fn main_menu(p: &Parser, in_tests: &dyn Fn(usize) -> bool) -> Option<(usize, usize, Vec<MenuNode>, Vec<String>)> {
    let toks = p.t;
    let mut best: Option<(usize, usize, Vec<MenuNode>, Vec<String>)> = None;
    for i in 0..toks.len() {
        if in_tests(i) || p.id(i) != Some("Menu") {
            continue;
        }
        let (path, _) = p.path(i);
        if path != ["Menu", "new"] {
            continue;
        }
        let Some((Arg::Menu(m, vars), k)) = p.expr(i) else { continue };
        if !m.iter().any(|n| matches!(n, MenuNode::Sub { .. })) {
            continue;
        }
        let end = toks[k - 1].e;
        if best.as_ref().map(|b| count_nodes(&b.2) < count_nodes(&m)).unwrap_or(true) {
            best = Some((toks[i].s, end, m, vars));
        }
    }
    best
}

/// Что нашлось на месте строки состояния.
enum StatusFound {
    /// `vec![StatusDef::all(vec![StatusItem::new(…), …])]`: диапазон в
    /// исходнике, пункты и команды, на которые они ссылаются.
    List {
        start: usize,
        end: usize,
        items: Vec<StatusEntry>,
        used: Vec<String>,
    },
    /// Только записи из нескольких `StatusDef::range`.
    Ranges,
    None,
}

/// Строка состояния: первый список `StatusItem::new` вне тестов.
fn status_line(p: &Parser, in_tests: &dyn Fn(usize) -> bool) -> StatusFound {
    let toks = p.t;
    let mut multi_status = false;
    for i in 0..toks.len() {
        if in_tests(i) || p.id(i) != Some("vec") || !p.is_p(i + 1, '!') || !p.is_p(i + 2, '[') {
            continue;
        }
        let (path, j) = p.path(i + 3);
        if path == ["StatusDef", "range"] {
            multi_status = true;
            continue;
        }
        if path != ["StatusDef", "all"] || !p.is_p(j, '(') || p.id(j + 1) != Some("vec") || !p.is_p(j + 2, '!') || !p.is_p(j + 3, '[') {
            continue;
        }
        let mut k = j + 4;
        let mut items = Vec::new();
        let mut used = Vec::new();
        let ok = loop {
            if p.is_p(k, ']') {
                break true;
            }
            let (ip, kk) = p.path(k);
            if ip != ["StatusItem", "new"] {
                break false;
            }
            let Some((a, kk)) = p.args(kk) else { break false };
            let [Arg::Str(text), Arg::Key(key), c] = a.as_slice() else { break false };
            let Some(command) = p.command(c, &mut used) else { break false };
            items.push(StatusEntry { text: text.clone(), key: key_name(key), command });
            k = kk;
            if p.is_p(k, ',') {
                k += 1;
            }
        };
        // ] ) [,] ]
        if !ok || !p.is_p(k, ']') || !p.is_p(k + 1, ')') {
            continue;
        }
        let mut z = k + 2;
        if p.is_p(z, ',') {
            z += 1;
        }
        if !p.is_p(z, ']') {
            continue;
        }
        return StatusFound::List { start: toks[i].s, end: toks[z].e, items, used };
    }
    if multi_status {
        StatusFound::Ranges
    } else {
        StatusFound::None
    }
}

/// Куда вставить `mod ui;`: после последнего `use` верхнего уровня, а без
/// них — после начальных комментариев `//!` и атрибутов `#![…]`.
fn ui_mod_position(src: &str, toks: &[Tok], brace: &[i32], in_mod: &[Vec<String>]) -> usize {
    let mut at = None;
    for (i, t) in toks.iter().enumerate() {
        if t.t == Tk::Id("use".into()) && brace[i] == 0 && in_mod[i].is_empty() {
            if let Some(k) = (i..toks.len()).find(|&k| toks[k].t == Tk::P(';')) {
                at = Some(line_bounds(src, toks[k].s).1);
            }
        }
    }
    at.unwrap_or_else(|| {
        let mut pos = 0;
        for line in src.split_inclusive('\n') {
            let t = line.trim_start();
            if t.starts_with("//!") || t.starts_with("#![") || t.is_empty() {
                pos += line.len();
            } else {
                break;
            }
        }
        pos
    })
}

/// Применить правки `(начало, конец, текст)` с конца исходника;
/// пересекающиеся пропускаются (не должно случаться).
fn apply_edits(src: &str, mut edits: Vec<(usize, usize, String)>) -> String {
    edits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let mut out = src.to_string();
    let mut last_start = usize::MAX;
    for (s, e, text) in edits {
        if e > last_start {
            continue;
        }
        out.replace_range(s..e, &text);
        last_start = s;
    }
    out
}
