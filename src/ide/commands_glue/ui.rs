//! Окна инструментов, справка, раскладка.

use super::imports::*;

impl Ide {
    pub(in crate::ide::commands_glue) fn command_ui(&mut self, app: &mut Program, c: u16) -> bool {
        match c {
            CM_SHOW_PALETTE | CM_SHOW_INSPECTOR | CM_SHOW_PROJECT | CM_SHOW_MESSAGES => {
                self.ensure_tools(app);
                let id = match c {
                    CM_SHOW_PALETTE | CM_SHOW_INSPECTOR => self.inspector,
                    CM_SHOW_PROJECT => self.project_win,
                    _ => self.messages,
                };
                if let Some(id) = id {
                    let in_props = app.find::<InspectorWindow>(id).map(|w| !w.components_focused()).unwrap_or(false);
                    if c == CM_SHOW_INSPECTOR && Self::current_window(app) == Some(id) && in_props {
                        if let Some(d) = Self::top_designer(app) {
                            app.focus(d);
                            return true;
                        }
                    }
                    app.focus(id);
                    if let Some(w) = app.find_mut::<InspectorWindow>(id) {
                        w.focus_part(c == CM_SHOW_PALETTE);
                    }
                }
                true
            }
            CM_SHOW_PROBLEMS => {
                self.show_problems(app);
                true
            }
            CM_PROB_GOTO => {
                let p = self.problems.and_then(|id| app.find::<ProblemsWindow>(id)).and_then(|w| w.current().cloned());
                if let Some(p) = p {
                    if !p.path.exists() {
                        Self::error(app, &format!("Файл не найден: {}", p.path.display()));
                        return true;
                    }
                    self.open_file(app, &p.path, Some((p.line, p.col)));
                }
                true
            }
            CM_LAYOUT => {
                self.apply_layout(app);
                true
            }
            CM_OPTIONS => {
                self.options(app);
                true
            }
            CM_ABOUT => {
                Self::about(app);
                true
            }
            CM_KEYS => {
                self.show_help(app, HC_KEYS);
                true
            }
            cm::HELP => {
                let ctx = app.help_ctx();
                self.show_help(app, ctx);
                true
            }
            _ => false,
        }
    }
}
