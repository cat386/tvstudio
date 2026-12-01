//! Команды дизайнера форм.

use super::imports::*;

impl Ide {
    pub(in crate::ide::commands_glue) fn command_designer(&mut self, app: &mut Program, c: u16) -> bool {
        match c {
            CM_NEW_FORM => {
                self.new_form(app);
                return true;
            }
            CM_OPEN_FORM => {
                self.choose_form(app);
                return true;
            }
            CM_REMOVE_FORM => {
                self.remove_form(app);
                return true;
            }
            CM_DS_PROPS => {
                self.form_props(app);
                return true;
            }
            CM_FORM_TEST => {
                self.test_form(app);
                return true;
            }
            CM_FORM_CODE => {
                self.form_code(app);
                return true;
            }
            CM_GRID | CM_TABNUM | CM_DS_DUP | CM_DS_FRONT | CM_DS_BACK | CM_DS_FORWARD | CM_DS_BACKWARD => {
                let Some(doc) = Self::top_doc(app) else { return true };
                let mut d = doc.borrow_mut();
                match c {
                    CM_GRID => {
                        d.grid = !d.grid;
                        d.touch();
                    }
                    CM_TABNUM => {
                        d.show_order = !d.show_order;
                        d.touch();
                    }
                    CM_DS_DUP => d.duplicate(),
                    CM_DS_FRONT => d.reorder(Reorder::Front),
                    CM_DS_BACK => d.reorder(Reorder::Back),
                    CM_DS_FORWARD => d.reorder(Reorder::Forward),
                    _ => d.reorder(Reorder::Backward),
                }
                return true;
            }
            c if (CM_ALIGN_BASE..CM_ALIGN_BASE + Align::ALL.len() as u16).contains(&c) => {
                if let Some(doc) = Self::top_doc(app) {
                    doc.borrow_mut().align(Align::ALL[(c - CM_ALIGN_BASE) as usize]);
                }
                return true;
            }
            c if (CM_INS_BASE..CM_INS_BASE + Kind::ALL.len() as u16).contains(&c) => {
                self.insert_kind(app, Kind::ALL[(c - CM_INS_BASE) as usize]);
                return true;
            }
            CM_PAL_INSERT => {
                let kind = self.inspector.and_then(|id| app.find::<InspectorWindow>(id)).map(|w| w.selected_kind());
                if let Some(k) = kind {
                    self.insert_kind(app, k);
                }
                return true;
            }
            _ => {}
        }
        false
    }

    pub(in crate::ide::commands_glue) fn insert_kind(&mut self, app: &mut Program, kind: Kind) {
        let Some(id) = Self::top_designer(app) else {
            return Self::info_box(app, "\x03Сначала откройте форму:\n\x03Форма → Новая форма или дерево проекта.");
        };
        if let Some(doc) = Self::top_doc(app) {
            doc.borrow_mut().insert(kind);
        }
        app.focus(id);
    }
}
