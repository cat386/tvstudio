//! Формы — в проект: поиск диалогов в исходниках, файлы `forms/*.tvf`,
//! подключение модулей в `main.rs`.

use crate::fileio::FileWalk;
use crate::model::{is_ident, Form};

use super::{extract, int_consts};

/// Отчёт: какие формы добавлены и что в них не попало.
#[derive(Clone, Debug, Default)]
pub struct FormsReport {
    /// (имя формы, файл программы, замечания).
    pub added: Vec<(String, String, Vec<String>)>,
    /// Формы, которые уже были в проекте.
    pub existing: Vec<String>,
}

impl FormsReport {
    pub fn summary(&self) -> String {
        let mut s = format!("добавлено форм: {}", self.added.len());
        if !self.existing.is_empty() {
            s.push_str(&format!(" (уже были: {})", self.existing.join(", ")));
        }
        for (f, file, notes) in &self.added {
            s.push_str(&format!("\n  {} ← {}", f, file));
            for n in notes {
                s.push_str(&format!("\n      · {}", n));
            }
        }
        s
    }
}

/// Убрать из `main.rs` объявление `const ИМЯ: u16 = …;` (с документацией).
fn remove_const(src: &str, name: &str) -> Option<String> {
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    let at = lines.iter().position(|l| {
        let t = l.trim_start_matches("pub ");
        t.starts_with(&format!("const {}:", name)) && t.trim_end().ends_with(';')
    })?;
    let mut from = at;
    while from > 0 && lines[from - 1].trim_start().starts_with("///") {
        from -= 1;
    }
    let mut out: String = lines[..from].concat();
    out.push_str(&lines[at + 1..].concat());
    Some(out)
}

/// Подключить в `main.rs` модули `ui` и `forms` (и команды `ui::cmd`).
fn ensure_mods(src: &str, with_cmds: bool) -> String {
    let mut s = src.to_string();
    let has = |s: &str, l: &str| s.lines().any(|x| x.trim() == l);
    let mut add = String::new();
    if !has(&s, "mod forms;") {
        add.push_str("mod forms;\n");
    }
    if !has(&s, "mod ui;") {
        add.push_str("mod ui;\n");
    }
    if with_cmds && !has(&s, "use ui::cmd::*;") {
        add.push_str("#[allow(unused_imports)]\nuse ui::cmd::*;\n");
    }
    if add.is_empty() {
        return s;
    }
    // Перед `mod ui;`, если он есть, иначе — после последнего `use` верхнего уровня.
    if let Some(pos) = s.find("\nmod ui;\n") {
        s.insert_str(pos + 1, &add.replace("mod ui;\n", ""));
        return s;
    }
    let mut pos = 0;
    let mut off = 0;
    for l in s.split_inclusive('\n') {
        off += l.len();
        if l.starts_with("use ") && l.trim_end().ends_with(';') {
            pos = off;
        }
    }
    if pos == 0 {
        for l in s.split_inclusive('\n') {
            let t = l.trim_start();
            if t.starts_with("//!") || t.starts_with("#![") || t.trim().is_empty() {
                pos += l.len();
            } else {
                break;
            }
        }
    }
    s.insert_str(pos, &format!("\n// Формы из кода — forms/*.tvf (генерирует TV Studio).\n{}", add));
    s
}

/// Найти диалоги в исходниках проекта и добавить их формами
/// (`forms/<имя>.tvf`). Код программы не меняется, кроме объявлений
/// модулей и переноса констант команд кнопок в модель.
pub fn extract_into_project(p: &mut crate::model::Project) -> Result<FormsReport, String> {
    use crate::codegen::GENERATED_MARK;
    use crate::model::{Action, CommandDef};
    let src_dir = p.dir.join("src");
    let main_path = src_dir.join("main.rs");
    let mut main = std::fs::read_to_string(&main_path).map_err(|e| format!("{}: {}", main_path.display(), e))?;
    // Значения команд: константы main.rs и команды модели.
    let mut known = int_consts(&main);
    for c in &p.app.commands {
        known.insert(c.name.clone(), c.value as i64);
    }
    let mut files = Vec::new();
    FileWalk { skip_dirs: &["forms"], ..FileWalk::new(&["rs"]) }.collect(&src_dir, &mut files);
    let mut report = FormsReport::default();
    let mut moved = false;
    let mut names: Vec<String> = p.forms.clone();
    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        if text.starts_with(GENERATED_MARK) || !(text.contains("Dialog::centered") || text.contains("Dialog::new") || text.contains("Window::new")) {
            continue;
        }
        let rel = p.rel(&f);
        let is_main = f == main_path;
        let mut extra = known.clone();
        if !is_main {
            extra.extend(int_consts(&text));
        }
        for x in extract(&text, &extra) {
            let mut form = x.form;
            let base = if is_ident(&form.name) { form.name.clone() } else { "dialog".to_string() };
            if p.forms.contains(&base) {
                report.existing.push(base);
                continue;
            }
            let name = if names.contains(&base) { (2..).map(|k| format!("{}_{}", base, k)).find(|n| !names.contains(n)).unwrap() } else { base };
            form.name = name.clone();
            // Команды кнопок — в модель.
            for (cname, value) in &x.commands {
                if p.app.commands.iter().any(|c| &c.name == cname) || crate::model::BUILTIN_COMMANDS.iter().any(|(b, _, _)| b == cname) {
                    continue;
                }
                p.app.commands.push(CommandDef {
                    name: cname.clone(),
                    value: *value as u16,
                    action: Action::None,
                    comment: format!("кнопка формы {}", name),
                });
                if let Some(m) = remove_const(&main, cname) {
                    main = m;
                    moved = true;
                }
            }
            form.save(&p.form_path(&name))?;
            names.push(name.clone());
            report.added.push((name, rel.clone(), x.notes));
        }
    }
    p.forms = names;
    if !report.added.is_empty() {
        main = ensure_mods(&main, moved || main.contains("use ui::cmd::*;"));
        std::fs::write(&main_path, main).map_err(|e| format!("{}: {}", main_path.display(), e))?;
    }
    p.save()?;
    let forms: Vec<Form> = p.forms.iter().filter_map(|n| Form::load(&p.form_path(n)).ok()).collect();
    crate::codegen::generate_all(p, &forms)?;
    Ok(report)
}
