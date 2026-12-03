//! Диалоги среды: свойства элемента, новый проект, новая форма,
//! параметры среды и программы, недавние проекты.

use std::path::PathBuf;

use tvision::*;

use crate::cmds::*;
use crate::json::{self, Json};
use crate::model::{is_crate_name, is_ident, AppModel, BuildOptions, Dependency, Form, FormClass, Kind, ProjectKind};
use crate::props::{self, Prop};

mod pages;
pub use pages::PagedDialog;
mod pick;
pub use pick::{browse_directory, choose_indexed, list_actions};
mod project;
mod quick;
pub use project::ProjectDialog;
pub use quick::{quick_pick, score, PickItem, QuickList};

// ======================================================================
// Окна без тени
// ======================================================================
//
// Окна tvision-rs рождаются с тенью (`sf::SHADOW`); в среде теней нет ни
// у одного окна. Всё, что среда показывает, идёт через эти функции:
// `exec` (модальные диалоги), `insert` (окна на рабочем столе) и свои
// `message_box` / `input_box` вместо библиотечных (те создают диалог внутри).

/// Окно без тени.
pub fn flat<T: View>(mut v: T) -> T {
    v.vs_mut().state &= !sf::SHADOW;
    if v.as_any().is::<Dialog>() && v.vs().help_ctx == 0 {
        v.vs_mut().help_ctx = HC_DIALOG;
    }
    v
}

/// Модальный диалог без тени (вместо `app.exec_dialog`). После него —
/// «пустое» оповещение: диалог, открытый в простое, а не из события, иначе
/// оставил бы устаревшую доступность команд (F2, Alt+← не сработали бы).
pub fn exec<T: View>(app: &mut Program, v: T) -> (u16, T) {
    let result = app.exec_dialog(flat(v));
    app.put_event(Event::Broadcast(Message::new(CM_REFRESH)));
    result
}

/// Окно на рабочий стол без тени (вместо `app.insert_window`).
pub fn insert<T: View>(app: &mut Program, v: T) -> ViewId {
    app.insert_window(flat(v))
}

/// Диалог сообщения без тени (для `ctx.exec` из представлений).
pub fn build_message_box(r: Rect, msg: &str, options: u16) -> Dialog {
    flat(tvision::build_message_box(r, msg, options))
}

/// Окно сообщения 40×9 в центре экрана, без тени.
pub fn message_box(app: &mut Program, msg: &str, options: u16) -> u16 {
    message_box_rect(app, Rect::new(0, 0, 40, 9), msg, options, true)
}

/// Окно сообщения заданного размера, без тени.
pub fn message_box_rect(app: &mut Program, r: Rect, msg: &str, options: u16, centered: bool) -> u16 {
    let mut d = build_message_box(r, msg, options);
    if !centered {
        d.win.group.vs.options &= !of::CENTERED;
    }
    exec(app, d).0
}

/// Выбор из списка (Enter или двойной щелчок — выбрать, Esc — отмена).
/// `Some(номер)` выбранного пункта.
pub fn choose(app: &mut Program, title: &str, items: &[String]) -> Option<usize> {
    let w = (items.iter().map(|s| tvision::text::cstr_width(s)).max().unwrap_or(10) as i32 + 6).clamp(36, 76);
    let h = (items.len() as i32).clamp(3, 14) + 6;
    let mut d = Dialog::centered(w, h, title);
    let mut list = ListBox::new(Rect::new(2, 2, w - 2, h - 4), 1, None);
    list.set_items(items.to_vec());
    let list_id = d.add(list);
    action_cancel(&mut d, h - 3, "~В~ыбрать");
    d.select(list_id);
    let (cmd, d) = exec(app, d);
    if cmd != cm::OK {
        return None;
    }
    d.win.group.find::<ListBox>(list_id).map(|l| l.focused).filter(|&i| i < items.len())
}

/// Окно ввода строки без тени (как `tvision::input_box`). `action` — надпись
/// кнопки действия: глагол («~Н~айти», «Со~х~ранить»), а не «OK».
/// `Some(текст)` — при подтверждении.
pub fn input_box(app: &mut Program, title: &str, label: &str, initial: &str, limit: usize, action: &str) -> Option<String> {
    input_box_with(app, title, label, initial, limit, action, None)
}

/// [`input_box`] с подсказками при наборе (например, [`path_completions`]).
pub fn input_box_with(
    app: &mut Program,
    title: &str,
    label: &str,
    initial: &str,
    limit: usize,
    action: &str,
    completer: Option<Completer>,
) -> Option<String> {
    let label_w = tvision::text::cstr_width(label) as i32;
    let w = (label_w + 30).clamp(30, 70);
    let mut d = Dialog::centered(w, 8, title);
    let mut line = InputLine::new(Rect::new(4 + label_w, 2, w - 3, 3), limit);
    if let Some(f) = completer {
        line = line.with_completer(f);
    }
    let il = d.add(line);
    d.add(Label::new(Rect::new(2, 2, 3 + label_w, 3), label, Some(il)));
    action_cancel(&mut d, 5, action);
    d.select(il);
    if let Some(v) = d.win.group.find_mut::<InputLine>(il) {
        v.set_text(initial);
    }
    let (cmd, d) = exec(app, d);
    if cmd != cm::OK {
        return None;
    }
    d.win.group.find::<InputLine>(il).map(|v| v.text())
}

/// Подсказки путей при наборе: имена в каталоге набранного пути, которые
/// начинаются с его последней части (без учёта регистра); каталоги — первыми
/// и с разделителем на конце. Без разделителя в тексте — ничего (это может
/// быть команда из PATH, например `git` или `rust-analyzer`).
pub fn path_completions(text: &str) -> Vec<String> {
    let Some(cut) = text.rfind(['/', '\\']) else { return Vec::new() };
    let (dir, prefix) = text.split_at(cut + 1);
    let sep = &text[cut..cut + 1];
    let low = prefix.to_lowercase();
    let Ok(rd) = std::fs::read_dir(if dir.is_empty() { "." } else { dir }) else { return Vec::new() };
    let mut v: Vec<(bool, String)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.to_lowercase().starts_with(&low).then(|| (e.path().is_dir(), name))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    v.into_iter().take(64).map(|(is_dir, name)| format!("{dir}{name}{}", if is_dir { sep } else { "" })).collect()
}

/// Строка «метка + поле ввода» (+ кнопка списка). Возвращает id поля.
pub fn field(d: &mut Dialog, x: i32, y: i32, label: &str, text: &str, w: i32, combo: Option<&[&str]>) -> ViewId {
    field_with(d, x, y, label, text, w, combo, None)
}

/// Поле пути: [`field`] с подсказками по файловой системе.
pub fn path_field(d: &mut Dialog, x: i32, y: i32, label: &str, text: &str, w: i32) -> ViewId {
    field_with(d, x, y, label, text, w, None, Some(Box::new(path_completions)))
}

#[allow(clippy::too_many_arguments)]
fn field_with(d: &mut Dialog, x: i32, y: i32, label: &str, text: &str, w: i32, combo: Option<&[&str]>, completer: Option<Completer>) -> ViewId {
    let iw = if combo.is_some() { w - 3 } else { w };
    let mut il = InputLine::new(Rect::new(x, y, x + iw, y + 1), 512);
    if let Some(f) = completer {
        il = il.with_completer(f);
    }
    il.set_text(text);
    let id = d.add(il);
    if let Some(items) = combo {
        d.add(Combo::new(Rect::new(x + iw, y, x + w, y + 1), id, cbx::NO_TRANSFER, items));
    }
    d.add(Label::new(Rect::new(2, y, x, y + 1), label, Some(id)));
    id
}

/// Кнопки OK и «Отмена» по центру строки `y`.
pub fn ok_cancel(d: &mut Dialog, y: i32) {
    action_cancel(d, y, "O~K~");
}

pub fn action_cancel(d: &mut Dialog, y: i32, action: &str) {
    let w = d.win.group.vs.size.x;
    d.add(Button::new(Rect::new(w / 2 - 14, y, w / 2, y + 2), action, cm::OK, bf::DEFAULT));
    d.add(Button::new(Rect::new(w / 2 + 1, y, w / 2 + 12, y + 2), "Отмена", cm::CANCEL, bf::NORMAL));
}

fn strs(v: &Value) -> Vec<Value> {
    v.as_list().map(|l| l.to_vec()).unwrap_or_default()
}

fn s_at(v: &[Value], i: usize) -> String {
    v.get(i).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

// ======================================================================
// Свойства элемента
// ======================================================================

/// Многострочное ли свойство для данного вида элемента.
fn is_multi(p: Prop, kind: Option<Kind>) -> bool {
    match p {
        Prop::Items => true,
        Prop::Text => matches!(kind, Some(Kind::StaticText) | Some(Kind::Memo) | Some(Kind::Table)),
        _ => false,
    }
}

/// Диалог всех свойств выделенного элемента (или формы).
pub fn props_dialog(form: &Form, sel: Option<usize>) -> (PagedDialog, Vec<Prop>) {
    let kind = sel.and_then(|i| form.controls.get(i)).map(|c| c.kind);
    let mut list = props::props_for(form, sel);
    let multiple = list.iter().map(|p| if is_multi(*p, kind) { 4 } else { 1 }).sum::<i32>() > 13;
    let section = |p: Prop| match p {
        Prop::Name
        | Prop::X
        | Prop::Y
        | Prop::W
        | Prop::H
        | Prop::FormName
        | Prop::FormTitle
        | Prop::FormClass
        | Prop::FormX
        | Prop::FormY
        | Prop::FormW
        | Prop::FormH => 0,
        Prop::Text | Prop::Items | Prop::Value | Prop::Min | Prop::Max | Prop::Step => 1,
        _ => 2,
    };
    if multiple {
        list.sort_by_key(|p| section(*p));
    }
    let title = match sel.and_then(|i| form.controls.get(i)) {
        Some(c) => format!("Свойства: {} ({})", c.name, c.kind.title()),
        None => format!("Свойства формы {}", form.name),
    };
    let mut d = Dialog::centered(66, 22, &title);
    d.win.group.vs.help_ctx = HC_PROPERTIES;
    let mut y = 4;
    let x = 16;
    let mut first = None;
    let mut pages = Vec::new();
    let mut names = Vec::new();
    let mut current_section = section(list[0]);
    let mut start = d.win.group.children.len();
    for p in &list {
        let rows = if is_multi(*p, kind) { 4 } else { 1 };
        if y + rows > 17 || (multiple && section(*p) != current_section && y > 4) {
            names.push(["Основное", "Данные", "Поведение"][current_section]);
            current_section = section(*p);
            pages.push(pages::ids_since(&d, start));
            start = d.win.group.children.len();
            y = 4;
        }
        if is_multi(*p, kind) {
            let sb = d.add(ScrollBar::new(Rect::new(x + 47, y, x + 48, y + 4)));
            let mut m = Memo::new(Rect::new(x, y, x + 47, y + 4), None, Some(sb));
            m.editor.set_text(&props::get_full(form, sel, *p));
            m.editor.modified = false;
            let id = d.add(m);
            d.add(Label::new(Rect::new(2, y, x, y + 1), p.label(kind), Some(id)));
            first.get_or_insert(id);
            y += 4;
        } else if p.is_bool() {
            let mut checkbox = CheckBoxes::check_boxes(Rect::new(x, y, x + 48, y + 1), &[""]);
            checkbox.value = u32::from(props::parse_bool(&props::get(form, sel, *p)).unwrap_or(false));
            let id = d.add(checkbox);
            d.add(Label::new(Rect::new(2, y, x, y + 1), p.label(kind), Some(id)));
            first.get_or_insert(id);
            y += 1;
        } else {
            let choices = props::choices(form, *p);
            let choices: Vec<&str> = choices.iter().map(String::as_str).collect();
            let id = field(&mut d, x, y, p.label(kind), &props::get(form, sel, *p), 48, (!choices.is_empty()).then_some(choices.as_slice()));
            first.get_or_insert(id);
            y += 1;
        }
    }
    names.push(["Основное", "Данные", "Поведение"][current_section]);
    pages.push(pages::ids_since(&d, start));
    let hint = if list.iter().any(|p| is_multi(*p, kind)) {
        "Данные списка: по одному пункту в строке."
    } else {
        "Tab — следующее поле. F1 — справка."
    };
    let hint = if pages.len() > 1 { format!("{hint}\nCtrl+PgUp/PgDn — разделы") } else { hint.into() };
    d.add(StaticText::new(Rect::new(2, 17, 64, 19), &hint));
    action_cancel(&mut d, 19, "Со~х~ранить");
    if let Some(f) = first {
        d.select(f);
    }
    let titles: Vec<String> = names.iter().enumerate().map(|(i, name)| format!("~{}~ {}", i + 1, name)).collect();
    let pages = titles.iter().zip(pages).map(|(title, ids)| (title.as_str(), ids)).collect();
    (PagedDialog::new(d, pages), list)
}

/// Применить данные диалога свойств. При ошибке форма не меняется.
pub fn apply_props(form: &mut Form, sel: Option<usize>, list: &[Prop], data: &Value) -> Result<(), String> {
    let kind = sel.and_then(|i| form.controls.get(i)).map(|c| c.kind);
    let vals = strs(data);
    let mut f = form.clone();
    for (i, p) in list.iter().enumerate() {
        let v = match vals.get(i) {
            Some(Value::U32(value)) if p.is_bool() => if *value == 0 { "нет" } else { "да" }.to_string(),
            _ => s_at(&vals, i),
        };
        if is_multi(*p, kind) {
            if v != props::get_full(&f, sel, *p) {
                props::set_full(&mut f, sel, *p, &v).map_err(|e| format!("{}: {}", p.label(kind), e))?;
            }
        } else if v != props::get(&f, sel, *p) {
            props::set(&mut f, sel, *p, &v).map_err(|e| format!("{}: {}", p.label(kind), e))?;
        }
    }
    *form = f;
    Ok(())
}

// ======================================================================
// Новый проект
// ======================================================================

/// Параметры нового проекта.
#[derive(Debug)]
pub struct NewProject {
    pub kind: ProjectKind,
    pub name: String,
    pub parent: PathBuf,
    /// Откуда брать tvision-rs; у программы на Rust — `None`.
    pub dep: Option<Dependency>,
}

/// Диалог «Новый проект». `ask_kind` — спросить тип проекта (tvision-rs или
/// просто Rust); без него (импорт) проект всегда на tvision-rs.
pub fn new_project_dialog(cfg: &Config, name: &str, title: &str, ask_kind: bool) -> ProjectDialog {
    let dy = if ask_kind { 3 } else { 0 };
    let mut d = Dialog::centered(72, 16 + dy, title);
    let kind = ask_kind.then(|| {
        let titles: Vec<&str> = ProjectKind::ALL.iter().map(|k| k.title()).collect();
        let k = d.add(RadioButtons::radio_buttons(Rect::new(16, 2, 70, 4), &titles));
        d.add(Label::new(Rect::new(2, 2, 16, 3), "~Т~ип", Some(k)));
        k
    });
    let first = field(&mut d, 16, 2 + dy, "~И~мя", name, 30, None);
    path_field(&mut d, 16, 4 + dy, "~К~аталог", &cfg.default_parent().display().to_string(), 54);
    let dependency_start = d.win.group.children.len();
    path_field(&mut d, 16, 6 + dy, "~t~vision-rs", &cfg.dep_value, 54);
    d.add(StaticText::new(Rect::new(3, 7 + dy, 70, 8 + dy), "ссылка git (https://…) или путь к каталогу tvision-rs на диске"));
    let dependency = pages::ids_since(&d, dependency_start);
    let about = if ask_kind {
        "Будет создан каталог «Каталог/Имя»: Cargo.toml, src/main.rs, файл\nпроекта .tvsp, а у приложения с формами — и форма «О программе»."
    } else {
        "Будет создан каталог «Каталог/Имя» с Cargo.toml, src/main.rs,\nфайлом проекта .tvsp и формой «О программе»."
    };
    d.add(StaticText::new(Rect::new(3, 9 + dy, 70, 12 + dy), about));
    action_cancel(&mut d, 13 + dy, "~С~оздать");
    d.select(kind.unwrap_or(first));
    ProjectDialog::new(d, kind, dependency)
}

/// Прочитать диалог «Новый проект» (`ask_kind` — как при его создании).
pub fn read_new_project(v: &Value, ask_kind: bool) -> Result<NewProject, String> {
    let mut v = strs(v);
    let kind = if ask_kind {
        let k = v.first().and_then(|x| x.as_u32()).unwrap_or(0) as usize;
        v.remove(0);
        ProjectKind::ALL.get(k).copied().unwrap_or_default()
    } else {
        ProjectKind::Tvision
    };
    let name = s_at(&v, 0).trim().to_string();
    if !is_crate_name(&name) {
        return Err(format!("«{}» не годится как имя пакета: латинские буквы, цифры, _ и -.", name));
    }
    let parent = PathBuf::from(s_at(&v, 1).trim());
    let dep = match kind {
        ProjectKind::Rust => None,
        ProjectKind::Tvision => Some(Dependency::detect(&s_at(&v, 2)).ok_or_else(|| "Укажите, откуда брать tvision-rs.".to_string())?),
    };
    Ok(NewProject { kind, name, parent, dep })
}

// ======================================================================
// Параметры сборки
// ======================================================================

/// Частые целевые платформы для списка «Цель».
const TARGETS: &[&str] = &[
    "x86_64-unknown-linux-gnu",
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "x86_64-pc-windows-gnu",
    "aarch64-pc-windows-msvc",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
];

/// Диалог «Параметры сборки»: OK — сохранить и собрать, `cm::YES` —
/// только сохранить. `packages` — участники workspace (для списка «Пакет»).
pub fn build_options_dialog(o: &BuildOptions, packages: &[String]) -> Dialog {
    let mut d = Dialog::centered(70, 22, "Параметры сборки");
    let x = 24;
    let (sel, custom) = match o.profile.trim() {
        "" | "dev" | "debug" => (0, ""),
        "release" => (1, ""),
        p => (2, p),
    };
    let mut rb = RadioButtons::radio_buttons(Rect::new(x, 2, x + 14, 5), &["~D~ebug", "~R~elease", "Сво~й~:"]);
    rb.value = sel;
    let prof = d.add(rb);
    d.add(Label::new(Rect::new(2, 2, x, 3), "~П~рофиль", Some(prof)));
    let mut il = InputLine::new(Rect::new(x + 14, 4, 68, 5), 64);
    il.set_text(custom);
    d.add(il);
    field(&mut d, x, 6, "~F~eatures", &o.features, 44, None);
    let mut cb = CheckBoxes::check_boxes(Rect::new(x, 7, 68, 9), &["~В~се features (--all-features)", "Без features по ~у~молчанию"]);
    cb.value = o.all_features as u32 | (o.no_default_features as u32) << 1;
    d.add(cb);
    field(&mut d, x, 10, "~Ц~ель (--target)", &o.target, 44, Some(TARGETS));
    let pk: Vec<&str> = packages.iter().map(|s| s.as_str()).collect();
    field(&mut d, x, 11, "П~а~кет (-p)", &o.package, 44, (!pk.is_empty()).then_some(&pk[..]));
    let mut lint =
        CheckBoxes::check_boxes(Rect::new(x, 12, 68, 14), &["Проверка Alt+F9 — c~l~ippy (вместо check)", "Запуск Ctrl+F9 — в ~о~кне сообщений"]);
    lint.value = u32::from(o.clippy) | u32::from(o.run_in_messages) << 1;
    d.add(lint);
    field(&mut d, x, 14, "~Д~оп. аргументы cargo", &o.extra, 44, None);
    field(&mut d, x, 15, "Ар~г~ументы программы", &o.run_args, 44, None);
    d.add(StaticText::new(
        Rect::new(3, 16, 68, 18),
        "Для Alt+F9, F9, Ctrl+F9 и тестов (очистка: профиль и цель).\nАргументы программы получает запуск: cargo run … -- аргументы.",
    ));
    d.add(Button::new(Rect::new(5, 19, 30, 21), "Сохранить и ~с~обрать", cm::OK, bf::DEFAULT));
    d.add(Button::new(Rect::new(31, 19, 47, 21), "Со~х~ранить", cm::YES, bf::NORMAL));
    d.add(Button::new(Rect::new(48, 19, 63, 21), "Отмена", cm::CANCEL, bf::NORMAL));
    d.select(prof);
    d
}

/// Прочитать диалог «Параметры сборки».
pub fn read_build_options(v: &Value) -> Result<BuildOptions, String> {
    let v = strs(v);
    let u = |i: usize| v.get(i).and_then(|x| x.as_u32()).unwrap_or(0);
    let profile = match u(0) {
        0 => String::new(),
        1 => "release".into(),
        _ => {
            let p = s_at(&v, 1).trim().to_string();
            if p.is_empty() || !p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("«{}» не годится как имя профиля: латинские буквы, цифры, - и _.", p));
            }
            p
        }
    };
    let flags = u(3);
    Ok(BuildOptions {
        profile,
        features: s_at(&v, 2).trim().to_string(),
        all_features: flags & 1 != 0,
        no_default_features: flags & 2 != 0,
        target: s_at(&v, 4).trim().to_string(),
        package: s_at(&v, 5).trim().to_string(),
        clippy: u(6) & 1 != 0,
        run_in_messages: u(6) & 2 != 0,
        extra: s_at(&v, 7).trim().to_string(),
        run_args: s_at(&v, 8).trim().to_string(),
    })
}

// ======================================================================
// Найти / заменить в файлах
// ======================================================================

const MASKS: &[&str] = &["*.rs", "*.rs *.toml", "*.toml", "*.md", "*.yaml *.json"];

/// Диалог «Найти в файлах» (`replace` — «Заменить в файлах»: ещё поле
/// замены). Поля заполнены прошлым запросом.
pub fn search_files_dialog(o: &crate::textsearch::SearchOptions, replace: bool) -> Dialog {
    let h = if replace { 15 } else { 13 };
    let mut d = Dialog::centered(64, h, if replace { "Заменить в файлах" } else { "Найти в файлах" });
    let x = 20;
    let first = field(&mut d, x, 2, "~Т~екст", &o.text, 40, None);
    let mut y = 4;
    if replace {
        field(&mut d, x, y, "За~м~енить на", &o.replace, 40, None);
        y += 2;
    }
    field(&mut d, x, y, "Мас~к~а файлов", &o.mask, 40, Some(MASKS));
    let mut cb = CheckBoxes::check_boxes(Rect::new(x, y + 2, 60, y + 4), &["~У~читывать регистр", "~Ц~елые слова"]);
    cb.value = o.case as u32 | (o.whole as u32) << 1;
    d.add(cb);
    d.add(StaticText::new(Rect::new(3, y + 4, 62, y + 5), "Маска: *.rs *.toml; пусто — все текстовые файлы проекта."));
    action_cancel(&mut d, h - 3, if replace { "~З~аменить..." } else { "~Н~айти" });
    d.select(first);
    d
}

/// Прочитать диалог «Найти / Заменить в файлах».
pub fn read_search_options(v: &Value, replace: bool) -> crate::textsearch::SearchOptions {
    let v = strs(v);
    let r = usize::from(replace);
    let flags = v.get(2 + r).and_then(|x| x.as_u32()).unwrap_or(0);
    crate::textsearch::SearchOptions {
        text: s_at(&v, 0),
        replace: if replace { s_at(&v, 1) } else { String::new() },
        mask: s_at(&v, 1 + r).trim().to_string(),
        case: flags & 1 != 0,
        whole: flags & 2 != 0,
    }
}

// ======================================================================
// Новая форма
// ======================================================================

pub fn new_form_dialog(existing: &[String]) -> Dialog {
    let name = (1..).map(|n| format!("form{}", n)).find(|n| !existing.contains(n)).unwrap();
    let mut d = Dialog::centered(58, 17, "Новая форма");
    let first = field(&mut d, 16, 2, "~И~мя", &name, 30, None);
    field(&mut d, 16, 3, "~З~аголовок", "Диалог", 36, None);
    field(&mut d, 16, 5, "~Ш~ирина", "50", 6, None);
    field(&mut d, 16, 6, "~В~ысота", "14", 6, None);
    let titles: Vec<&str> = FormClass::ALL.iter().map(|c| c.title()).collect();
    let class = d.add(RadioButtons::radio_buttons(Rect::new(16, 8, 52, 10), &titles));
    d.add(Label::new(Rect::new(2, 8, 16, 9), "~К~ласс", Some(class)));
    d.add(StaticText::new(Rect::new(3, 11, 56, 13), "Имя: латиница, цифры и _.\nДиалог ждёт ответа; окно остаётся открытым."));
    action_cancel(&mut d, 14, "~С~оздать");
    d.select(first);
    d
}

pub fn read_new_form(v: &Value, existing: &[String]) -> Result<Form, String> {
    let v = strs(v);
    let name = s_at(&v, 0).trim().to_string();
    if !is_ident(&name) {
        return Err(format!("«{}» не годится как имя формы.", name));
    }
    if existing.contains(&name) {
        return Err(format!("Форма «{}» уже есть в проекте.", name));
    }
    let mut f = Form::new(&name, &s_at(&v, 1));
    f.w = s_at(&v, 2).trim().parse::<i32>().unwrap_or(50).clamp(30, 200);
    f.h = s_at(&v, 3).trim().parse::<i32>().unwrap_or(14).clamp(6, 80);
    f.class = FormClass::ALL.get(v.get(4).and_then(|x| x.as_u32()).unwrap_or(0) as usize).copied().unwrap_or_default();
    if f.class == FormClass::Window {
        // Немодальное окно закрывается своей рамкой или кнопкой «Закрыть» (cm::CLOSE).
        let mut close = f.new_control(Kind::Button, f.w / 2 - 6, f.h - 3);
        close.name = "close".into();
        close.text = "~З~акрыть".into();
        close.command = "cm::CLOSE".into();
        f.controls.push(close);
        return Ok(f);
    }
    // Кнопки OK и «Отмена» — у нижнего края.
    let mut ok = f.new_control(Kind::Button, f.w / 2 - 13, f.h - 3);
    ok.name = "ok".into();
    ok.default = true;
    let mut cancel = f.new_control(Kind::Button, f.w / 2 + 1, f.h - 3);
    cancel.name = "cancel".into();
    cancel.text = "Отмена".into();
    cancel.command = "cm::CANCEL".into();
    f.controls.push(ok);
    f.controls.push(cancel);
    Ok(f)
}

// ======================================================================
// Параметры программы (модели)
// ======================================================================

pub fn app_options_dialog(app: &AppModel, forms: &[String]) -> Dialog {
    let mut d = Dialog::centered(60, 12, "Параметры программы");
    d.win.group.vs.help_ctx = HC_APP_MODEL;
    let first = field(&mut d, 18, 2, "~З~аголовок", &app.title, 38, None);
    let mut cb = CheckBoxes::check_boxes(Rect::new(18, 4, 56, 5), &["~Р~усские надписи tvision-rs"]);
    cb.value = u32::from(app.russian);
    let cb = d.add(cb);
    d.add(Label::new(Rect::new(2, 4, 18, 5), "~Я~зык", Some(cb)));
    let items: Vec<&str> = forms.iter().map(|s| s.as_str()).collect();
    field(&mut d, 18, 6, "~С~тартовая форма", &app.startup_form, 30, Some(&items));
    action_cancel(&mut d, 9, "Со~х~ранить");
    d.select(first);
    d
}

pub fn read_app_options(app: &mut AppModel, v: &Value, forms: &[String]) -> Result<(), String> {
    let v = strs(v);
    let start = s_at(&v, 2).trim().to_string();
    if !start.is_empty() && !forms.contains(&start) {
        return Err(format!("В проекте нет формы «{}».", start));
    }
    app.title = s_at(&v, 0);
    app.russian = v.get(1).and_then(|x| x.as_u32()).unwrap_or(0) & 1 != 0;
    app.startup_form = start;
    Ok(())
}

// ======================================================================
// Параметры среды
// ======================================================================

/// Сервер LSP для Cargo.toml по умолчанию: crates-lsp (версии и features
/// зависимостей). Установка: `cargo install --locked crates-lsp`.
pub const TOML_LSP_DEFAULT: &str = "crates-lsp";

/// Настройки среды (файл `tvstudio.json` в каталоге настроек пользователя).
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Тема: 0 — gruvbox, 1 — классическая, 2 — чёрно-белая.
    pub theme: u32,
    /// Сохранять все файлы перед сборкой.
    pub autosave: bool,
    /// Программа cargo.
    pub cargo: String,
    pub git: String,
    /// tvision-rs для новых проектов: git (иначе путь).
    pub dep_git: bool,
    pub dep_value: String,
    /// Недавние проекты (файлы .tvsp).
    pub recent: Vec<String>,
    /// Сервер LSP для редактора кода (дополнение, переходы, диагностика).
    pub lsp_enabled: bool,
    /// Команда запуска сервера (по умолчанию — `rust-analyzer`).
    pub lsp_command: String,
    /// Сервер для файлов `.toml` (Cargo.toml): по умолчанию
    /// `crates-lsp`; пустая строка — не запускать.
    pub toml_lsp_command: String,
    /// Редактор кода: подсветка строки и столбца курсора.
    pub hl_line: bool,
    pub hl_col: bool,
    /// Закрывать скобки и кавычки в редакторе кода.
    pub auto_close: bool,
    /// Список дополнения сам при наборе имени.
    pub auto_complete: bool,
    /// Форматировать файлы .rs программой rustfmt при сохранении.
    pub fmt_on_save: bool,
    /// Команда rustfmt.
    pub rustfmt: String,
    /// Отладчик: пусто — rust-lldb/rust-gdb/lldb/gdb из PATH.
    pub debugger: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: 0,
            autosave: true,
            cargo: "cargo".into(),
            git: "git".into(),
            dep_git: true,
            dep_value: "https://github.com/cat386/tvision-rs".into(),
            recent: Vec::new(),
            lsp_enabled: true,
            lsp_command: "rust-analyzer".into(),
            toml_lsp_command: TOML_LSP_DEFAULT.into(),
            hl_line: true,
            hl_col: true,
            auto_close: true,
            auto_complete: true,
            fmt_on_save: true,
            rustfmt: "rustfmt".into(),
            debugger: String::new(),
        }
    }
}

impl Config {
    /// Путь к файлу настроек.
    pub fn path() -> Option<PathBuf> {
        if let Ok(p) = std::env::var("TVSTUDIO_CONFIG") {
            return Some(PathBuf::from(p));
        }
        #[cfg(windows)]
        let base = std::env::var("APPDATA").ok().map(PathBuf::from);
        #[cfg(not(windows))]
        let base =
            std::env::var("XDG_CONFIG_HOME").ok().map(PathBuf::from).or_else(|| std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(".config")));
        base.map(|b| b.join("tvstudio.json"))
    }

    pub fn load() -> Config {
        let Some(p) = Self::path() else { return Config::default() };
        let Ok(s) = std::fs::read_to_string(p) else { return Config::default() };
        let Ok(j) = json::parse(&s) else { return Config::default() };
        Self::from_json(&j)
    }

    /// Настройки из разобранного файла (недостающее — по умолчанию).
    pub fn from_json(j: &Json) -> Config {
        let mut c = Config::default();
        c.theme = j.int("theme", 0).clamp(0, 2) as u32;
        c.autosave = j.bool("autosave", true);
        c.cargo = Some(j.str("cargo")).filter(|s| !s.is_empty()).unwrap_or(c.cargo);
        c.git = Some(j.str("git")).filter(|s| !s.trim().is_empty()).unwrap_or(c.git);
        c.dep_git = j.bool("dep_git", true);
        c.dep_value = Some(j.str("dep_value")).filter(|s| !s.is_empty()).unwrap_or(c.dep_value);
        c.recent = j.strings("recent");
        c.lsp_enabled = j.bool("lsp_enabled", true);
        c.hl_line = j.bool("hl_line", true);
        c.hl_col = j.bool("hl_col", true);
        c.auto_close = j.bool("auto_close", true);
        c.auto_complete = j.bool("auto_complete", true);
        c.fmt_on_save = j.bool("fmt_on_save", true);
        c.rustfmt = Some(j.str("rustfmt")).filter(|s| !s.trim().is_empty()).unwrap_or(c.rustfmt);
        if let Some(crate::json::Json::Str(s)) = j.get("debugger") {
            c.debugger = s.clone();
        }
        c.lsp_command = Some(j.str("lsp_command")).filter(|s| !s.trim().is_empty()).unwrap_or(c.lsp_command);
        // Пустая строка — сервер Cargo.toml выключен; нет ключа — по умолчанию.
        // taplo (прежний сервер) больше не поддерживается — заменяется на crates-lsp.
        if let Some(Json::Str(t)) = j.get("toml_lsp_command") {
            let t = t.trim();
            c.toml_lsp_command = if t.starts_with("taplo") { TOML_LSP_DEFAULT.into() } else { t.to_string() };
        }
        c
    }

    pub fn save(&self) {
        let Some(p) = Self::path() else { return };
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let j = Json::obj(vec![
            ("theme", Json::i(self.theme as i64)),
            ("autosave", Json::Bool(self.autosave)),
            ("cargo", Json::s(&self.cargo)),
            ("git", Json::s(&self.git)),
            ("dep_git", Json::Bool(self.dep_git)),
            ("dep_value", Json::s(&self.dep_value)),
            ("recent", Json::from_strings(&self.recent)),
            ("lsp_enabled", Json::Bool(self.lsp_enabled)),
            ("lsp_command", Json::s(&self.lsp_command)),
            ("toml_lsp_command", Json::s(&self.toml_lsp_command)),
            ("hl_line", Json::Bool(self.hl_line)),
            ("hl_col", Json::Bool(self.hl_col)),
            ("auto_close", Json::Bool(self.auto_close)),
            ("auto_complete", Json::Bool(self.auto_complete)),
            ("fmt_on_save", Json::Bool(self.fmt_on_save)),
            ("rustfmt", Json::s(&self.rustfmt)),
            ("debugger", Json::s(&self.debugger)),
        ]);
        let _ = std::fs::write(p, j.to_pretty());
    }

    /// Каталог для нового проекта: рядом с последним проектом, иначе —
    /// текущий каталог (но не каталог сборки самой среды `target/…`).
    pub fn default_parent(&self) -> PathBuf {
        if let Some(p) = self.recent.first().map(PathBuf::from).and_then(|f| f.parent()?.parent().map(|d| d.to_path_buf())) {
            if p.is_dir() {
                return p;
            }
        }
        let cwd = std::env::current_dir().unwrap_or_default();
        // Запуск из target/release: поднимаемся выше каталога target.
        let mut c = cwd.as_path();
        while let Some(parent) = c.parent() {
            if c.file_name().map(|n| n == "target").unwrap_or(false) {
                return parent.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| parent.to_path_buf());
            }
            c = parent;
        }
        cwd
    }

    /// Запомнить недавний проект.
    pub fn add_recent(&mut self, file: &str) {
        self.recent.retain(|r| r != file);
        self.recent.insert(0, file.to_string());
        self.recent.truncate(10);
    }

    /// Палитра приложения по теме.
    pub fn palette(&self) -> Vec<Attr> {
        use tvision::color::palettes;
        match self.theme {
            1 => palettes::APP_COLOR.to_vec(),
            2 => palettes::APP_BLACK_WHITE.to_vec(),
            _ => {
                if tvision::color::color_mode() == tvision::color::ColorMode::Ansi16 {
                    palettes::APP_COLOR.to_vec()
                } else {
                    palettes::GRUVBOX.to_vec()
                }
            }
        }
    }
}

pub fn options_dialog(cfg: &Config) -> PagedDialog {
    let mut d = Dialog::centered(90, 22, "Параметры среды");
    d.win.group.vs.help_ctx = HC_PAGED_DIALOG;
    let mut groups = Vec::new();
    let start = d.win.group.children.len();
    let mut th = RadioButtons::radio_buttons(Rect::new(18, 4, 62, 7), &["~g~ruvbox (256 цветов)", "~к~лассическая", "~ч~ёрно-белая"]);
    th.value = cfg.theme;
    let th = d.add(th);
    d.add(Label::new(Rect::new(2, 4, 18, 5), "~Т~ема", Some(th)));
    let mut autosave = CheckBoxes::check_boxes(Rect::new(2, 9, 63, 10), &["~С~охранять всё перед сборкой"]);
    autosave.value = u32::from(cfg.autosave);
    d.add(autosave);
    groups.push(pages::ids_since(&d, start));

    let start = d.win.group.children.len();
    path_field(&mut d, 18, 4, "~c~argo", &cfg.cargo, 44);
    path_field(&mut d, 18, 7, "~о~тладчик", &cfg.debugger, 44);
    path_field(&mut d, 18, 10, "t~v~ision-rs", &cfg.dep_value, 44);
    d.add(StaticText::new(
        Rect::new(2, 12, 63, 15),
        "Отладчик: rust-lldb, gdb… Пусто — подбор из PATH.\ntvision-rs: Git или каталог для новых проектов.\nУстановка инструментов — в справке F1.",
    ));
    groups.push(pages::ids_since(&d, start));

    let start = d.win.group.children.len();
    let mut enabled = CheckBoxes::check_boxes(Rect::new(2, 4, 63, 5), &["Включить серверы ~L~SP"]);
    enabled.value = u32::from(cfg.lsp_enabled);
    d.add(enabled);
    path_field(&mut d, 18, 7, "Сервер ~R~ust", &cfg.lsp_command, 44);
    path_field(&mut d, 18, 10, "Сервер ~T~OML", &cfg.toml_lsp_command, 44);
    d.add(StaticText::new(
        Rect::new(2, 12, 63, 15),
        "Rust: rust-analyzer. TOML: crates-lsp.\nПустой сервер TOML — выключен.\nДиагностика — Код → Серверы LSP.",
    ));
    groups.push(pages::ids_since(&d, start));

    let start = d.win.group.children.len();
    let mut editor = CheckBoxes::check_boxes(
        Rect::new(2, 4, 63, 9),
        &[
            "Подсвечивать ~с~троку курсора",
            "Подсвечивать с~т~олбец курсора",
            "~r~ustfmt при сохранении (.rs)",
            "~З~акрывать скобки и кавычки",
            "~П~одсказки при наборе",
        ],
    );
    editor.value = u32::from(cfg.hl_line)
        | (u32::from(cfg.hl_col) << 1)
        | (u32::from(cfg.fmt_on_save) << 2)
        | (u32::from(cfg.auto_close) << 3)
        | (u32::from(cfg.auto_complete) << 4);
    d.add(editor);
    groups.push(pages::ids_since(&d, start));
    d.add(StaticText::new(Rect::new(3, 17, 63, 18), "Ctrl+PgUp/PgDn — разделы. F1 — справка."));
    action_cancel(&mut d, 19, "Со~х~ранить");
    PagedDialog::new(d, ["~1~ Общие", "~2~ Инструменты", "~3~ Серверы", "~4~ Редактор"].into_iter().zip(groups).collect())
}

pub fn read_options(cfg: &mut Config, v: &Value) {
    let v = strs(v);
    cfg.theme = v.first().and_then(|x| x.as_u32()).unwrap_or(0).min(2);
    let flags = v.get(1).and_then(|x| x.as_u32()).unwrap_or(1);
    cfg.autosave = flags & 1 != 0;
    cfg.lsp_enabled = v.get(5).and_then(|x| x.as_u32()).unwrap_or(1) != 0;
    let cargo = s_at(&v, 2);
    if !cargo.trim().is_empty() {
        cfg.cargo = cargo.trim().to_string();
    }
    cfg.debugger = s_at(&v, 3).trim().to_string();
    let dv = s_at(&v, 4);
    if let Some(dep) = Dependency::detect(&dv) {
        cfg.dep_git = matches!(dep, Dependency::Git(_));
        cfg.dep_value = dv.trim().to_string();
    }
    let lsp = s_at(&v, 6);
    if !lsp.trim().is_empty() {
        cfg.lsp_command = lsp.trim().to_string();
    }
    // Сервер Cargo.toml (crates-lsp): пустое поле — выключен.
    cfg.toml_lsp_command = s_at(&v, 7).trim().to_string();
    let hl = v.get(8).and_then(|x| x.as_u32()).unwrap_or(31);
    cfg.hl_line = hl & 1 != 0;
    cfg.hl_col = hl & 2 != 0;
    cfg.fmt_on_save = hl & 4 != 0;
    cfg.auto_close = hl & 8 != 0;
    cfg.auto_complete = hl & 16 != 0;
}

// ======================================================================
// Недавние проекты
// ======================================================================

pub fn recent_dialog(recent: &[String]) -> (Dialog, ViewId) {
    let mut d = Dialog::centered(70, 16, "Недавние проекты");
    let sb = d.add(ScrollBar::new(Rect::new(66, 2, 67, 12)));
    let mut l = ListBox::new(Rect::new(2, 2, 66, 12), 1, Some(sb));
    l.set_items(recent.to_vec());
    let id = d.add(l);
    action_cancel(&mut d, 13, "~О~ткрыть");
    d.select(id);
    (d, id)
}

#[cfg(test)]
mod tests;
