//! Синхронизация инспектора и дерева проекта.

use super::imports::*;

impl Ide {
    pub(in crate::ide) fn sync_windows(&mut self, app: &mut Program) {
        self.sync_form_names(app);
        let mut errors = Vec::new();
        for id in Self::windows::<DesignWindow>(app) {
            if let Some(w) = app.find_mut::<DesignWindow>(id) {
                w.sync_from_doc();
                if let Some(e) = w.doc.borrow_mut().error.take() {
                    errors.push(e);
                }
            }
        }
        let doc = Self::top_doc(app);
        if let Some(id) = self.inspector {
            if let Some(w) = app.find_mut::<InspectorWindow>(id) {
                w.attach(doc);
            }
        }
        if self.tree_dirty {
            self.tree_dirty = false;
            if let Some(id) = self.project_win {
                let p = self.project.clone();
                if let Some(w) = app.find_mut::<ProjectWindow>(id) {
                    w.set_project(p.as_ref());
                }
            }
        }
        for e in errors {
            if self.headless {
                self.say(app, &format!("Ошибка: {}", e));
                self.last_error = Some(e);
            } else {
                Self::error(app, &e);
            }
        }
    }
}
