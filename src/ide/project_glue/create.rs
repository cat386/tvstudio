//! Новый проект, импорт, недавние.

use super::imports::*;

impl Ide {
    pub(in crate::ide) fn new_project(&mut self, app: &mut Program) {
        let (cmd, d) = dialogs::exec(app, dialogs::new_project_dialog(&self.cfg, "my_app", "Новый проект", true));
        if cmd != cm::OK {
            return;
        }
        let np = match dialogs::read_new_project(&d.get_data(), true) {
            Ok(n) => n,
            Err(e) => return Self::error(app, &e),
        };
        if self.project.is_some() && !self.close_project(app) {
            return;
        }
        let Some(dep) = np.dep else {
            match Project::create_rust(&np.parent, &np.name) {
                Ok(p) => {
                    let file = p.file();
                    let main = p.dir.join("src").join("main.rs");
                    self.open_project(app, &file);
                    if let Some(id) = self.open_file(app, &main, None) {
                        app.focus(id);
                    }
                    self.say(app, "Новый проект на Rust создан. F9 — собрать, Ctrl+F9 — запустить.");
                }
                Err(e) => Self::error(app, &e),
            }
            return;
        };
        match Project::create(&np.parent, &np.name, &dep) {
            Ok(p) => {
                if let Err(e) = self.load_forms(app, &p).and_then(|forms| codegen::generate_all(&p, &forms)) {
                    Self::error(app, &e);
                }
                let file = p.file();
                self.open_project(app, &file);
                self.open_form(app, "about");
                self.say(app, "Новый проект создан. F9 — собрать, Ctrl+F9 — запустить.");
            }
            Err(e) => Self::error(app, &e),
        }
    }

    pub(in crate::ide) fn import(&mut self, app: &mut Program) {
        let d = FileDialog::new("*.rs", "Импорт программы tvision-rs — главный файл", "~И~мя", fd::OPEN_BUTTON, 112);
        let (cmd, d) = dialogs::exec(app, d);
        if cmd == cm::CANCEL {
            return;
        }
        let main = d.file_name();
        let stem = if main.file_name().map(|f| f == "main.rs").unwrap_or(false) {
            main.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
        } else {
            main.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
        };
        let (cmd, d) = dialogs::exec(app, dialogs::new_project_dialog(&self.cfg, &stem, "Импорт: новый проект", false));
        if cmd != cm::OK {
            return;
        }
        let np = match dialogs::read_new_project(&d.get_data(), false) {
            Ok(n) => n,
            Err(e) => return Self::error(app, &e),
        };
        if self.project.is_some() && !self.close_project(app) {
            return;
        }
        let Some(dep) = np.dep else { return };
        match crate::importer::import_program(&main, &np.parent, &np.name, &dep) {
            Ok((p, report)) => {
                let file = p.file();
                self.open_project(app, &file);
                self.say(app, &format!("Импортировано из {}: {}", main.display(), report.summary()));
                let src = p.dir.join("src").join("main.rs");
                self.open_file(app, &src, None);
            }
            Err(e) => Self::error(app, &e),
        }
    }

    pub(in crate::ide) fn choose_project_file(&mut self, app: &mut Program) {
        let d = FileDialog::new(&format!("*.{}", PROJECT_EXT), "Открыть проект", "~И~мя", fd::OPEN_BUTTON, 110);
        let (cmd, d) = dialogs::exec(app, d);
        if cmd != cm::CANCEL {
            let f = d.file_name();
            self.open_project(app, &f);
        }
    }

    pub(in crate::ide) fn recent(&mut self, app: &mut Program) {
        if self.cfg.recent.is_empty() {
            return Self::info_box(app, "\x03Недавних проектов пока нет.");
        }
        let (d, list) = dialogs::recent_dialog(&self.cfg.recent);
        let (cmd, d) = dialogs::exec(app, d);
        if cmd == cm::OK {
            let i = d.win.group.find::<ListBox>(list).map(|l| l.focused).unwrap_or(0);
            if let Some(f) = self.cfg.recent.get(i).cloned() {
                self.open_project(app, Path::new(&f));
            }
        }
    }
}
