//! Раскладка панелей и поиск окон на рабочем столе.

use super::imports::*;

impl Ide {
    pub fn form_tools(&self) -> bool {
        self.project.as_ref().map(|p| p.has_forms()).unwrap_or(false)
    }

    pub(in crate::ide) fn layout(&self, app: &Program) -> [Rect; 4] {
        let s = app.desktop().group.vs.size;
        let lw = (s.x / 5).clamp(18, 26);
        let rw = (s.x / 4).clamp(26, 36);
        let bh = (s.y / 4).clamp(5, 9) - 2;
        let h = s.y - bh;
        let messages = Rect::new(0, h, s.x, s.y);
        if self.form_tools() {
            let ph = (h / 3).max(6).min((h - 10).max(3));
            [Rect::new(s.x - rw, 0, s.x, ph), Rect::new(s.x - rw, ph, s.x, h), messages, Rect::new(0, 0, s.x - rw, h)]
        } else {
            [Rect::new(s.x - lw, 0, s.x, h), Rect::new(s.x - rw, 0, s.x, h), messages, Rect::new(0, 0, s.x - lw, h)]
        }
    }

    pub(in crate::ide) fn alive(app: &Program, id: Option<ViewId>) -> bool {
        id.map(|i| app.desktop().group.index_of(i).is_some()).unwrap_or(false)
    }

    pub fn windows<T: View>(app: &Program) -> Vec<ViewId> {
        app.desktop().group.children.iter().filter(|c| c.as_any().is::<T>()).map(|c| c.vs().id).collect()
    }

    pub fn current_window(app: &Program) -> Option<ViewId> {
        app.desktop().group.current_view().map(|v| v.vs().id)
    }

    pub fn top_designer(app: &Program) -> Option<ViewId> {
        Self::windows::<DesignWindow>(app).last().copied()
    }

    pub fn top_doc(app: &Program) -> Option<DocRef> {
        Self::top_designer(app).and_then(|id| app.find::<DesignWindow>(id)).map(|w| w.doc.clone())
    }
}
