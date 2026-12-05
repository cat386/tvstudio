//! Импорт программы в новый проект: копирование исходников и данных,
//! перенос меню и команд в модель.

use std::path::{Path, PathBuf};

use crate::model::{Dependency, Project};
use crate::rustlex::{lex, Tk};

use super::convert::{convert_source, Report};

fn copy_dir(from: &Path, to: &Path, files: &mut Vec<String>) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {}", to.display(), e))?;
    for e in std::fs::read_dir(from).map_err(|e| format!("{}: {}", from.display(), e))?.flatten() {
        let p = e.path();
        let dst = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &dst, files)?;
        } else {
            std::fs::copy(&p, &dst).map_err(|e| format!("{}: {}", p.display(), e))?;
            files.push(dst.display().to_string());
        }
    }
    Ok(())
}

/// Относительный путь от каталога `from` до `to` (оба абсолютные).
pub fn relative_path(from: &Path, to: &Path) -> PathBuf {
    let f: Vec<_> = from.components().collect();
    let t: Vec<_> = to.components().collect();
    let common = f.iter().zip(t.iter()).take_while(|(a, b)| a == b).count();
    if common == 0 {
        return to.to_path_buf();
    }
    let mut p = PathBuf::new();
    for _ in common..f.len() {
        p.push("..");
    }
    for c in &t[common..] {
        p.push(c.as_os_str());
    }
    p
}

/// Импортировать программу: `main` — главный файл (`*.rs`; если он
/// называется `main.rs`, копируется весь его каталог), проект создаётся в
/// `parent/name`. Путь `Dependency::Path` задаётся от каталога проекта.
pub fn import_program(main: &Path, parent: &Path, name: &str, dep: &Dependency) -> Result<(Project, Report), String> {
    let src = std::fs::read_to_string(main).map_err(|e| format!("{}: {}", main.display(), e))?;
    let src_dir = main.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    // Пустой проект: Cargo.toml, каталоги, файл проекта.
    let mut p = Project::create(parent, name, dep)?;
    let dir = p.dir.clone();
    let mut report = Report::default();
    let mut files = Vec::new();
    // Каталог программы целиком (если главный файл — main.rs своего каталога).
    if main.file_name().map(|f| f == "main.rs").unwrap_or(false) {
        for e in std::fs::read_dir(&src_dir).map_err(|e| e.to_string())?.flatten() {
            let path = e.path();
            if path == main {
                continue;
            }
            let dst = dir.join("src").join(e.file_name());
            if path.is_dir() {
                copy_dir(&path, &dst, &mut files)?;
            } else {
                std::fs::copy(&path, &dst).map_err(|e| format!("{}: {}", path.display(), e))?;
                files.push(dst.display().to_string());
            }
        }
    }
    // Модули из #[path = "…"] (каталог модуля) и файлы include_str!/include_bytes!.
    let toks = lex(&src);
    for (i, t) in toks.iter().enumerate() {
        match &t.t {
            Tk::Id(s) if s == "path" && i > 1 && toks[i - 1].t == Tk::P('[') => {
                if let (Some(Tk::P('=')), Some(Tk::Str(rel))) = (toks.get(i + 1).map(|x| &x.t), toks.get(i + 2).map(|x| &x.t)) {
                    let from = src_dir.join(rel);
                    if let (Some(fd), Some(rd)) = (from.parent(), Path::new(rel).parent()) {
                        let to = dir.join("src").join(rd);
                        if fd.is_dir() && fd != src_dir && !to.exists() {
                            copy_dir(fd, &to, &mut files)?;
                        } else if from.is_file() {
                            let _ = std::fs::create_dir_all(to.as_path());
                            let dst = dir.join("src").join(rel);
                            std::fs::copy(&from, &dst).map_err(|e| e.to_string())?;
                            files.push(dst.display().to_string());
                        }
                    }
                }
            }
            Tk::Id(s) if (s == "include_str" || s == "include_bytes") && toks.get(i + 1).map(|x| x.t == Tk::P('!')).unwrap_or(false) => {
                if let Some(Tk::Str(rel)) = toks.get(i + 3).map(|x| &x.t) {
                    let from = src_dir.join(rel);
                    let dst = dir.join("src").join(rel);
                    if from.is_file() && !dst.exists() {
                        if let Some(d) = dst.parent() {
                            let _ = std::fs::create_dir_all(d);
                        }
                        std::fs::copy(&from, &dst).map_err(|e| e.to_string())?;
                        files.push(dst.display().to_string());
                    }
                }
            }
            _ => {}
        }
    }
    // Данные примеров tvision-rs: «examples/data/…» от каталога пакета.
    if src.contains("\"examples/data/") || src.contains("join(\"examples/data") {
        let data = src_dir.join("data");
        let data = if data.is_dir() { data } else { src_dir.parent().map(|d| d.join("data")).unwrap_or_default() };
        if data.is_dir() {
            copy_dir(&data, &dir.join("examples").join("data"), &mut files)?;
            report.notes.push("данные скопированы в examples/data".into());
        }
    }
    // Главный файл: меню, строка состояния и команды — в модель.
    let (code, app, conv) = convert_source(&src, name);
    std::fs::write(dir.join("src").join("main.rs"), code).map_err(|e| e.to_string())?;
    report.menu = conv.menu;
    report.status = conv.status;
    report.had_menu = conv.had_menu;
    report.had_status = conv.had_status;
    report.commands = conv.commands;
    report.notes.extend(conv.notes);
    report.files = files;
    // У импортированной программы своя модель — форма «О программе» не нужна.
    let _ = std::fs::remove_file(p.form_path("about"));
    p.app = app;
    p.forms.clear();
    p.open_files = vec!["src/main.rs".into()];
    p.save()?;
    crate::codegen::generate_all(&p, &[])?;
    Ok((p, report))
}
