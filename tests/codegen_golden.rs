//! Эталоны генератора, импортёра и извлечения форм.
//!
//! Страховка от непреднамеренных изменений: вывод сверяется байт в байт
//! с файлами в `tests/golden/`.
//!
//! * `codegen/<пример>/…` — всё, что `codegen::generate_all` пишет для
//!   `examples/data_json` и `examples/data_sqlite` (с отпечатками входов);
//! * `import/<имя>.rs`, `import/<имя>.txt` — `importer::convert_source` для
//!   программ из `import/input/` (текст и отчёт с моделью приложения);
//! * `extract/<имя>.txt` — `formextract::extract` для тех же программ.
//!
//! Если изменение задумано, эталоны пересоздаются так:
//! `UPDATE_GOLDEN=1 cargo test --test codegen_golden`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tvstudio::codegen;
use tvstudio::model::{Form, Project};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn golden_dir() -> PathBuf {
    root().join("tests").join("golden")
}

fn updating() -> bool {
    std::env::var_os("UPDATE_GOLDEN").is_some()
}

/// Сверить `text` с эталоном `rel` (или записать эталон при UPDATE_GOLDEN).
fn check(rel: &str, text: &str, failures: &mut Vec<String>) {
    let path = golden_dir().join(rel);
    if updating() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        return;
    }
    match std::fs::read(&path) {
        Ok(old) if old == text.as_bytes() => {}
        Ok(old) => {
            let old = String::from_utf8_lossy(&old);
            let line = old.lines().zip(text.lines()).position(|(a, b)| a != b).map(|i| i + 1);
            failures.push(format!("{}: отличается (первая разная строка: {:?})", rel, line.unwrap_or(0)));
        }
        Err(e) => failures.push(format!("{}: нет эталона ({})", rel, e)),
    }
}

fn report(failures: Vec<String>) {
    assert!(failures.is_empty(), "вывод изменился:\n{}\nЕсли так задумано: UPDATE_GOLDEN=1 cargo test --test codegen_golden", failures.join("\n"));
}

/// Все файлы каталога (относительные пути через «/»), по порядку.
fn files(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut v = Vec::new();
    walk(dir, dir, &mut v);
    v.sort();
    v
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()));
        } else {
            std::fs::copy(&p, to.join(e.file_name())).unwrap();
        }
    }
}

/// Генерация в чистую копию примера: только файл проекта, формы и Cargo.toml.
fn generate(name: &str) -> (PathBuf, Vec<String>) {
    let src = root().join("examples").join(name);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("codegen_golden").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tvsp = format!("{}.tvsp", name);
    std::fs::copy(src.join(&tvsp), dir.join(&tvsp)).unwrap();
    std::fs::copy(src.join("Cargo.toml"), dir.join("Cargo.toml")).unwrap();
    copy_dir(&src.join("forms"), &dir.join("forms"));
    let before = files(&dir);
    let p = Project::load(&dir.join(&tvsp)).unwrap();
    let forms: Vec<Form> = p.forms.iter().map(|n| Form::load(&p.form_path(n)).unwrap()).collect();
    let changed = codegen::generate_all(&p, &forms).unwrap();
    assert!(!changed.is_empty(), "{}: генератор ничего не записал", name);
    // Повторный запуск ничего не меняет.
    assert!(codegen::generate_all(&p, &forms).unwrap().is_empty(), "{}: повторная генерация что-то изменила", name);
    // Сверяем всё, что появилось или изменилось (Cargo.toml — тоже).
    let out = files(&dir).into_iter().filter(|f| !before.contains(f) || f == "Cargo.toml").collect();
    (dir, out)
}

#[test]
fn codegen_matches_golden() {
    let mut failures = Vec::new();
    for name in ["data_json", "data_sqlite"] {
        let (dir, out) = generate(name);
        let rel_dir = format!("codegen/{}", name);
        if updating() {
            let _ = std::fs::remove_dir_all(golden_dir().join(&rel_dir));
        } else {
            let want = files(&golden_dir().join(&rel_dir));
            if want != out {
                failures.push(format!("{}: другой набор файлов: {:?}, эталон {:?}", name, out, want));
            }
        }
        for f in &out {
            check(&format!("{}/{}", rel_dir, f), &std::fs::read_to_string(dir.join(f)).unwrap(), &mut failures);
        }
    }
    report(failures);
}

fn inputs() -> Vec<(String, String)> {
    let dir = golden_dir().join("import").join("input");
    files(&dir)
        .into_iter()
        .map(|f| {
            let src = std::fs::read_to_string(dir.join(&f)).unwrap().replace("\r\n", "\n");
            (f.trim_end_matches(".rs").to_string(), src)
        })
        .collect()
}

#[test]
fn importer_matches_golden() {
    let ins = inputs();
    assert!(ins.len() >= 4, "нет входов импортёра");
    let mut failures = Vec::new();
    for (name, src) in &ins {
        let (out, app, rep) = tvstudio::importer::convert_source(src, name);
        check(&format!("import/{}.rs", name), &out, &mut failures);
        check(&format!("import/{}.txt", name), &format!("{}\n\n{:#?}\n\n{:#?}\n", rep.summary(), rep, app), &mut failures);
    }
    report(failures);
}

#[test]
fn formextract_matches_golden() {
    let mut failures = Vec::new();
    for (name, src) in inputs() {
        let found = tvstudio::formextract::extract(&src, &HashMap::new());
        check(&format!("extract/{}.txt", name), &format!("{:#?}\n", found), &mut failures);
    }
    report(failures);
}
