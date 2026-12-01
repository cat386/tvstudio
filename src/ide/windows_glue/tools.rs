//! Дерево проекта, инспектор и сообщения.

use super::imports::*;

impl Ide {
    pub fn ensure_tools(&mut self, app: &mut Program) {
        let l = self.layout(app);
        if !Self::alive(app, self.project_win) {
            let mut w = ProjectWindow::new(l[0]);
            w.set_project(self.project.as_ref());
            self.project_win = Some(dialogs::insert(app, w));
        }
        let mut changed = false;
        if self.form_tools() {
            if !Self::alive(app, self.inspector) {
                self.inspector = Some(dialogs::insert(app, InspectorWindow::new(l[1])));
                changed = true;
            }
        } else if let Some(id) = self.inspector.take() {
            if app.desktop().group.index_of(id).is_some() {
                app.desktop_mut().group.remove(id);
                changed = true;
            }
        }
        if changed {
            if let Some(v) = self.project_win.and_then(|id| app.group.view_mut(id)) {
                v.change_bounds(l[0]);
            }
        }
        if !Self::alive(app, self.messages) {
            self.messages = Some(dialogs::insert(app, MessagesWindow::new(l[2])));
        }
    }

    pub(in crate::ide) fn apply_layout(&mut self, app: &mut Program) {
        self.ensure_tools(app);
        let l = self.layout(app);
        let set = |app: &mut Program, id: Option<ViewId>, r: Rect| {
            if let Some(id) = id {
                if let Some(v) = app.group.view_mut(id) {
                    v.change_bounds(r);
                }
            }
        };
        set(app, self.project_win, l[0]);
        set(app, self.inspector, l[1]);
        set(app, self.messages, l[2]);
    }
}
