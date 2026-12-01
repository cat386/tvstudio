//! Генерация кода проекта.

use super::imports::*;

impl Ide {
    pub(in crate::ide::project_glue) fn load_forms(&self, app: &Program, p: &Project) -> Result<Vec<Form>, String> {
        let open: Vec<DocRef> =
            Self::windows::<DesignWindow>(app).into_iter().filter_map(|id| app.find::<DesignWindow>(id).map(|w| w.doc.clone())).collect();
        p.forms
            .iter()
            .map(|name| {
                let path = p.form_path(name);
                if let Some(d) = open.iter().find(|d| same_file(&d.borrow().path, &path)) {
                    return Ok(d.borrow().form.clone());
                }
                Form::load(&path)
            })
            .collect()
    }

    pub fn generate(&mut self, app: &mut Program, quiet: bool) -> bool {
        let Some(p) = self.project.clone() else { return false };
        if !p.has_forms() {
            if !quiet {
                self.say(app, "Проект на Rust: генерировать нечего — весь код ваш.");
            }
            return true;
        }
        let forms = match self.load_forms(app, &p) {
            Ok(forms) => forms,
            Err(e) => {
                Self::error(app, &e);
                return false;
            }
        };
        let warnings = codegen::check_project(&p, &forms);
        for w in &warnings {
            self.msgs(app).push(MsgEntry { text: format!("модель: {}", w), kind: MsgKind::Warning, loc: None });
        }
        match codegen::generate_all(&p, &forms) {
            Ok(changed) => {
                for id in Self::windows::<CodeWindow>(app) {
                    if let Some(w) = app.find_mut::<CodeWindow>(id) {
                        let path = w.path();
                        if changed.iter().any(|c| same_file(c, &path)) {
                            let ed = w.editor_mut();
                            ed.fe.load_file();
                            ed.fe.editor.modified = false;
                            ed.mark_saved();
                        }
                    }
                }
                if !quiet || !changed.is_empty() {
                    let list: Vec<String> = changed.iter().map(|c| p.rel(c)).collect();
                    let text = if list.is_empty() {
                        "Код не изменился.".to_string()
                    } else {
                        format!("Сгенерировано: {}", list.join(", "))
                    };
                    self.say(app, &text);
                }
                self.tree_dirty = true;
                true
            }
            Err(e) => {
                Self::error(app, &e);
                false
            }
        }
    }
}
