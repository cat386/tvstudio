//! SQL-консоль в студии: выбор базы, выполнение запроса, подтверждение
//! изменений (Проект → SQL-консоль).

use std::path::{Path, PathBuf};

use super::*;
use crate::dialogs;

/// Файлы баз SQLite таблиц проекта (без повторов, по порядку таблиц).
fn project_databases(p: &crate::model::Project) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for t in p.data.iter().filter(|t| t.is_sqlite()) {
        let f = crate::datarun::data_file(&p.dir, t);
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

/// Один и тот же файл (с учётом `..` и регистра в Windows).
#[cfg(feature = "sqlite")]
fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

impl Ide {
    /// Проект → SQL-консоль…: база из таблиц проекта или любая через диалог
    /// открытия. Окно этой базы уже открыто — наверх.
    pub(super) fn open_sql_console(&mut self, app: &mut Program, path: Option<PathBuf>) {
        if !cfg!(feature = "sqlite") {
            return Self::info_box(app, "\x03Студия собрана без SQLite\n\x03(--no-default-features):\n\x03SQL-консоль недоступна.");
        }
        let path = match path {
            Some(p) => p,
            None => {
                let dbs = self.project.as_ref().map(project_databases).unwrap_or_default();
                let chosen = if dbs.is_empty() {
                    None
                } else {
                    let dir = self.project.as_ref().map(|p| p.dir.clone()).unwrap_or_default();
                    let mut items: Vec<String> =
                        dbs.iter().map(|f| f.strip_prefix(&dir).unwrap_or(f).display().to_string().replace('\\', "/")).collect();
                    items.push("Другой файл...".into());
                    match dialogs::choose(app, "SQL-консоль: база", &items) {
                        None => return,
                        Some(i) => dbs.get(i).cloned(),
                    }
                };
                match chosen {
                    Some(f) => f,
                    None => {
                        let d = FileDialog::new("*.db", "SQL-консоль: файл базы SQLite", "~И~мя", fd::OPEN_BUTTON, 113);
                        let (cmd, d) = dialogs::exec(app, d);
                        if cmd == cm::CANCEL {
                            return;
                        }
                        d.file_name()
                    }
                }
            }
        };
        self.open_sql_window(app, &path);
    }

    #[cfg(not(feature = "sqlite"))]
    fn open_sql_window(&mut self, _app: &mut Program, _path: &Path) {}

    #[cfg(feature = "sqlite")]
    fn open_sql_window(&mut self, app: &mut Program, path: &Path) {
        use crate::sqlconsole::SqlWindow;
        if let Some(id) = Self::windows::<SqlWindow>(app).into_iter().find(|&id| app.find::<SqlWindow>(id).is_some_and(|w| same_file(&w.path, path)))
        {
            app.focus(id);
            return;
        }
        if let Some(d) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            if let Err(e) = std::fs::create_dir_all(d) {
                return Self::error(app, &format!("{}: {e}", d.display()));
            }
        }
        let r = app.desktop().group.vs.extent().grown(-2, -1);
        match SqlWindow::open(r, path) {
            Ok(w) => {
                dialogs::insert(app, w);
            }
            Err(e) => Self::error(app, &e),
        }
    }

    /// SQL-консоль, если она верхнее окно.
    #[cfg(feature = "sqlite")]
    fn top_sql_window(app: &Program) -> Option<ViewId> {
        Self::current_window(app).filter(|&id| app.find::<crate::sqlconsole::SqlWindow>(id).is_some())
    }

    #[cfg(not(feature = "sqlite"))]
    pub(super) fn sql_run(&mut self, _app: &mut Program) {}

    #[cfg(not(feature = "sqlite"))]
    pub(super) fn sql_table(&mut self, _app: &mut Program) {}

    /// Выбор таблицы в дереве консоли: показать её строки.
    #[cfg(feature = "sqlite")]
    pub(super) fn sql_table(&mut self, app: &mut Program) {
        use crate::sqlconsole::SqlWindow;
        let Some(id) = Self::top_sql_window(app) else { return };
        let Some(w) = app.find_mut::<SqlWindow>(id) else { return };
        let Some(t) = w.tree_table() else { return };
        let q = format!("SELECT * FROM {}", w.db.quote_ident(&t));
        w.set_query(&q);
        self.sql_run(app);
    }

    /// Выполнить запрос верхней консоли. Изменения — в транзакции, затем
    /// вопрос «Применить» / «Отменить».
    #[cfg(feature = "sqlite")]
    pub(super) fn sql_run(&mut self, app: &mut Program) {
        use crate::sqlconsole::{execute, finish, Outcome, SqlWindow};
        let Some(id) = Self::top_sql_window(app) else { return };
        let Some(w) = app.find_mut::<SqlWindow>(id) else { return };
        let text = w.query_text();
        w.remember(&text);
        // Своя ссылка на соединение: транзакция живёт, пока открыт вопрос
        // «Применить?», а окно на это время отдаётся диалогу.
        let (db, path) = (w.db.clone(), w.path.clone());
        let (tx, changed, schema) = match execute(&db, &text) {
            Err(e) => {
                w.clear_rows();
                return w.set_status(&format!("■ Ошибка: {e}"));
            }
            Ok(Outcome::Rows { rows }) => return w.show_rows(rows),
            Ok(Outcome::Pending { tx, changed, schema, .. }) => (tx, changed, schema),
        };
        let apply = confirm_changes(app, changed, schema);
        let done = finish(tx, apply);
        let Some(w) = app.find_mut::<SqlWindow>(id) else { return };
        w.clear_rows();
        match done {
            Ok(()) if apply => {
                let mut s = format!("Применено. Изменено строк: {changed}.");
                if schema {
                    s.push_str(" Структура базы изменена.");
                }
                w.set_status(&s);
                w.refresh_tree();
                self.reload_data_windows(app, &path);
            }
            Ok(()) => w.set_status("Отменено: база не изменилась."),
            Err(e) => w.set_status(&format!("■ Ошибка: {e}")),
        }
    }

    /// Окна записей таблиц с этим файлом базы — перечитать.
    #[cfg(feature = "sqlite")]
    fn reload_data_windows(&self, app: &mut Program, path: &Path) {
        use crate::datarun::{data_file, DataWindow};
        let Some(p) = self.project.as_ref() else { return };
        for id in Self::windows::<DataWindow>(app) {
            let Some(w) = app.find_mut::<DataWindow>(id) else { continue };
            let Some(t) = p.data.iter().find(|t| t.name == w.table) else { continue };
            if same_file(&data_file(&p.dir, t), path) {
                let r = w.inner.model.borrow_mut().reload();
                if r.is_ok() {
                    w.inner.refresh();
                }
            }
        }
    }
}

/// «Изменится строк: N. Применить?» — `true`, если «Применить».
#[cfg(feature = "sqlite")]
fn confirm_changes(app: &mut Program, changed: u64, schema: bool) -> bool {
    let mut text = format!("\x03Изменится строк: {changed}.");
    if schema {
        text.push_str("\n\x03Запрос меняет структуру базы.");
    }
    text.push_str("\n\x03Изменения выполнены в транзакции:\n\x03применить их или отменить?");
    let mut d = Dialog::centered(52, 10, "Изменение базы");
    d.add(StaticText::new(Rect::new(2, 2, 50, 6), &text));
    let ok = d.add(Button::new(Rect::new(10, 7, 24, 9), "~П~рименить", cm::OK, bf::DEFAULT));
    d.add(Button::new(Rect::new(27, 7, 41, 9), "~О~тменить", cm::CANCEL, bf::NORMAL));
    d.select(ok);
    let (cmd, _) = dialogs::exec(app, d);
    cmd == cm::OK
}
