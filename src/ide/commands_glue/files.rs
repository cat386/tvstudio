//! Файлы и стандартные команды редактора.

use super::imports::*;

impl Ide {
    pub(in crate::ide::commands_glue) fn command_files(&mut self, app: &mut Program, c: u16, _info: &Info) -> bool {
        match c {
            cm::NEW => {
                self.open_file(app, Path::new(""), None);
                true
            }
            cm::OPEN => {
                let d = FileDialog::new("*.rs", "Открыть файл", "~И~мя", fd::OPEN_BUTTON, 111);
                let (cmd, d) = dialogs::exec(app, d);
                if cmd != cm::CANCEL {
                    let f = d.file_name();
                    if f.extension().map(|x| x == PROJECT_EXT).unwrap_or(false) {
                        self.open_project(app, &f);
                    } else {
                        self.open_file(app, &f, None);
                    }
                }
                true
            }
            cm::SAVE_ALL => {
                let e = self.save_all(app);
                if !e.is_empty() {
                    Self::error(app, &e.join("\n"));
                }
                true
            }
            cm::DOS_SHELL => {
                app.dos_shell("Введите exit, чтобы вернуться в TV Studio.");
                true
            }
            cm::CLOSE_ALL => {
                for id in Self::windows::<CodeWindow>(app).into_iter().chain(Self::windows::<DesignWindow>(app)) {
                    app.put_event(Event::Command(Message::with(cm::CLOSE, Info::Id(id))));
                }
                true
            }
            cm::UNDO | cm::REDO => {
                let Some(doc) = Self::top_doc(app) else { return false };
                if c == cm::UNDO {
                    doc.borrow_mut().undo()
                } else {
                    doc.borrow_mut().redo()
                }
                true
            }
            CM_GOTO => {
                let Some(id) = Self::current_window(app).filter(|&id| app.find::<CodeWindow>(id).is_some()) else { return true };
                if let Some(s) = input_box(app, "Перейти к строке", "~Н~омер строки", "", 10, "~П~ерейти") {
                    if let Ok(n) = s.trim().parse::<usize>() {
                        if let Some(w) = app.find_mut::<CodeWindow>(id) {
                            w.goto(n.max(1), 1);
                        }
                    }
                }
                true
            }
            _ => false,
        }
    }
}
