//! Запуск и завершение среды.

use super::imports::*;

impl Ide {
    /// Начало работы: окна-инструменты, проект или файлы из командной строки.
    pub fn startup(&mut self, app: &mut Program, args: Vec<String>) {
        app.palette = self.cfg.palette();
        MenuClock::install(app);
        let diag_hint = self.lsp_state.hint.clone();
        let hint: Box<dyn Fn(u16) -> String> = Box::new(move |ctx| match ctx {
            HC_DESIGNER => String::new(),
            HC_PALETTE => "Enter — добавить на форму".into(),
            HC_PROJECT => "Enter — открыть".into(),
            HC_MESSAGES => "Enter — к месту ошибки".into(),
            HC_EDITOR => diag_hint.borrow().clone(),
            _ => String::new(),
        });
        if let Some(sl) = app.status_line_mut() {
            sl.hint = Some(hint);
        }
        self.ensure_tools(app);
        let mut opened = false;
        for a in &args {
            let p = PathBuf::from(a);
            if p.extension().map(|x| x == PROJECT_EXT).unwrap_or(false) {
                self.open_project(app, &p);
                opened = true;
            } else if p.is_dir() {
                if let Some(f) = find_project_file(&p) {
                    self.open_project(app, &f);
                    opened = true;
                } else if p.join("Cargo.toml").is_file() {
                    match Project::adopt_rust(&p) {
                        Ok(proj) => {
                            let f = proj.file();
                            self.open_project(app, &f);
                            self.say(app, &format!("Создан проект на Rust для каталога {} ({}).", proj.dir.display(), f.display()));
                            opened = true;
                        }
                        Err(e) => Self::error(app, &e),
                    }
                } else {
                    self.say(
                        app,
                        &format!("Это не исходники Rust: в каталоге {} нет ни файла проекта .{}, ни Cargo.toml.", p.display(), PROJECT_EXT),
                    );
                }
            } else {
                self.open_file(app, &p, None);
                opened = true;
            }
        }
        if !opened && !self.headless {
            if let Some(f) = self.cfg.recent.first().cloned().filter(|f| Path::new(f).exists()) {
                self.open_project(app, Path::new(&f));
                opened = true;
            }
        }
        if !opened && args.is_empty() {
            self.show_start(app);
        }
        self.idle(app);
    }

    /// Завершение: запомнить открытые файлы и настройки.
    pub fn shutdown(&mut self, app: &mut Program) {
        if let Some(job) = &self.job {
            job.kill();
        }
        for c in [self.lsp.take(), self.lsp_toml.take()].into_iter().flatten() {
            c.stop();
        }
        if let Some(p) = &mut self.project {
            let files: Vec<String> = Self::windows::<CodeWindow>(app)
                .into_iter()
                .filter_map(|id| app.find::<CodeWindow>(id).map(|w| w.path()))
                .filter(|f| !f.as_os_str().is_empty())
                .map(|f| p.rel(&f))
                .collect();
            p.open_files = files;
            let _ = p.save();
        }
        if !self.headless {
            self.cfg.save();
        }
    }
}