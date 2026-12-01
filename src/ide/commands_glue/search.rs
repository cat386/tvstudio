//! Поиск текста по файлам проекта.

use super::imports::*;

impl Ide {
    pub(in crate::ide::commands_glue) fn find_in_files(&mut self, app: &mut Program) {
        let Some(dir) = self.base_dir() else { return };
        let Some(what) = input_box(app, "Найти в файлах", "~Т~екст", "", 128, "~Н~айти") else { return };
        if what.is_empty() {
            return;
        }
        let low = what.to_lowercase();
        let mut files = Vec::new();
        collect_files(&dir, &mut files, 0);
        self.msgs(app).clear();
        self.say(app, &format!("— Поиск «{}»", what));
        let mut n = 0;
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else { continue };
            for (i, line) in text.lines().enumerate() {
                if let Some(pos) = line.to_lowercase().find(&low) {
                    let col = line[..pos.min(line.len())].chars().count() + 1;
                    let rel = f.strip_prefix(&dir).unwrap_or(&f).display().to_string();
                    self.msgs(app).push(MsgEntry {
                        text: format!("{}:{}:{}: {}", rel, i + 1, col, line.trim()),
                        kind: MsgKind::Found,
                        loc: Some((rel, i + 1, col)),
                    });
                    n += 1;
                }
            }
        }
        self.say(app, &format!("— Найдено: {}", n));
        if let Some(id) = self.messages {
            app.focus(id);
        }
    }
}

pub(in crate::ide) fn collect_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 8 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    v.sort();
    for p in v {
        let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if p.is_dir() {
            if name != "target" && !name.starts_with('.') {
                collect_files(&p, out, depth + 1);
            }
        } else if ["rs", "toml", FORM_EXT, "md", "txt", "yaml", "yml", "json"].iter().any(|e| p.extension().map(|x| x == *e).unwrap_or(false)) {
            out.push(p);
        }
    }
}

impl Ide {
    /// Перейти к файлу проекта: список с фильтром по набору (имя файла
    /// важнее пути), Enter — открыть в редакторе.
    pub(in crate::ide::commands_glue) fn goto_file(&mut self, app: &mut Program) {
        let Some(dir) = self.base_dir() else { return };
        let mut files = Vec::new();
        collect_files(&dir, &mut files, 0);
        // Формы открываются в дизайнере — из дерева проекта.
        files.retain(|f| f.extension().is_none_or(|x| x != FORM_EXT));
        let items: Vec<dialogs::PickItem> = files
            .iter()
            .map(|f| {
                let rel = f.strip_prefix(&dir).unwrap_or(f).display().to_string();
                let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                dialogs::PickItem::new(rel, name)
            })
            .collect();
        let Some(i) = dialogs::quick_pick(app, "Перейти к файлу", items, "") else { return };
        if let Some(id) = self.open_file(app, &files[i], None) {
            app.focus(id);
        }
    }
}
