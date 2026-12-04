//! Записи таблиц данных в студии: окно [`DataWindow`] и правка записей.

use tvision::mvc::edit_record;
use tvision::*;

use super::*;
use crate::cmds::*;
use crate::datarun::{open_model, DataWindow};
use crate::dialogs;

impl Ide {
    /// Проект → Записи таблицы…: окно записей таблицы `name` (без имени —
    /// единственная таблица или выбор из списка). Открытое — наверх.
    pub(super) fn open_records(&mut self, app: &mut Program, name: Option<&str>) {
        let Some(p) = self.project.clone() else { return };
        if p.data.is_empty() {
            return Self::info_box(app, "\x03В проекте нет таблиц данных.\n\x03Создайте их: Проект → Данные.");
        }
        let name = match name {
            Some(n) => n.to_string(),
            None if p.data.len() == 1 => p.data[0].name.clone(),
            None => {
                let names: Vec<String> = p.data.iter().map(|t| format!("{} — {}", t.name, t.title)).collect();
                let (mut d, list) = dialogs::recent_dialog(&names);
                d.win.title = "Записи таблицы".into();
                let (cmd, d) = dialogs::exec(app, d);
                if cmd != cm::OK {
                    return;
                }
                let i = d.win.group.find::<ListBox>(list).map(|l| l.focused).unwrap_or(0);
                p.data[i.min(p.data.len() - 1)].name.clone()
            }
        };
        let Some(t) = p.data.iter().find(|t| t.name == name) else { return };
        if let Some(id) = Self::windows::<DataWindow>(app).into_iter().find(|&id| app.find::<DataWindow>(id).is_some_and(|w| w.table == name)) {
            app.focus(id);
            return;
        }
        let model = match open_model(&p.dir, t) {
            Ok(m) => m,
            Err(e) => return Self::error(app, &e),
        };
        let r = app.desktop().group.vs.extent().grown(-2, -1);
        dialogs::insert(app, DataWindow::new(r, t, model));
    }

    /// Окно записей, если оно верхнее.
    fn top_data_window(app: &Program) -> Option<ViewId> {
        Self::current_window(app).filter(|&id| app.find::<DataWindow>(id).is_some())
    }

    /// Добавить, изменить или удалить запись в верхнем окне записей.
    pub(super) fn data_record(&mut self, app: &mut Program, c: u16) {
        let Some(id) = Self::top_data_window(app) else { return };
        let Some((model, caption, current)) = app.find::<DataWindow>(id).map(|w| (w.inner.model.clone(), w.inner.caption.clone(), w.inner.current()))
        else {
            return;
        };
        let schema = model.borrow().schema().clone();
        let result = match c {
            CM_DATA_ADD => {
                let Some(rec) = edit_record(app, &schema, &schema.new_record(), &format!("{caption}: новая запись")) else { return };
                model.borrow_mut().add(rec).map(Some)
            }
            CM_DATA_EDIT => {
                let Some(i) = current else { return };
                let rec = model.borrow().get(i).cloned();
                let Some(rec) = rec else { return };
                let Some(new) = edit_record(app, &schema, &rec, &caption) else { return };
                model.borrow_mut().update(i, new).map(Some)
            }
            _ => {
                let Some(i) = current else { return };
                let what = model.borrow().get(i).map(|r| r.text(0)).unwrap_or_default();
                let q = format!("\x03Удалить запись «{what}»?\n\x03Файл данных изменится сразу.");
                if message_box(app, &q, mf::CONFIRMATION | mf::YES_BUTTON | mf::NO_BUTTON) != cm::YES {
                    return;
                }
                model.borrow_mut().remove(i).map(|_| None)
            }
        };
        match result {
            Ok(row) => {
                if let Some(w) = app.find_mut::<DataWindow>(id) {
                    w.inner.refresh();
                    if let Some(i) = row {
                        w.inner.select(i);
                    }
                }
            }
            Err(e) => Self::error(app, &e),
        }
    }

    /// Закрыть окна записей (таблицы изменились или проект закрыт).
    pub(super) fn close_data_windows(app: &mut Program) {
        for id in Self::windows::<DataWindow>(app) {
            app.desktop_mut().group.remove(id);
        }
    }
}
