//! Таблицы данных в студии: Проект → Данные… («Мастер данных», этап 3).
//!
//! [`TablesEditor`] — список таблиц проекта (Добавить, Изменить, Удалить,
//! Выше, Ниже). Изменить — вложенный [`TableEditor`]: имя, заголовок, файл,
//! номер окна и список полей. Поле правится диалогом с проверкой до
//! закрытия ([`ItemDialog`]). Все редакторы работают с копиями: «Отмена»
//! в списке таблиц отбрасывает всё.

use tvision::*;

use crate::appdesign::item_dialog::ItemDialog;
use crate::cmds::*;
use crate::dialogs::{build_message_box, flat};
use crate::model::{AppModel, DataEditor, DataField, DataKind, DataTable, Form, FormClass};
use crate::toolwins::Relay;

/// Метки вложенных диалогов.
const TAG_EDIT: u16 = 1;
const TAG_INFO: u16 = 2;

fn pad(s: &str, w: usize) -> String {
    let n = tvision::text::str_width(s);
    if n >= w {
        s.to_string()
    } else {
        format!("{}{}", s, " ".repeat(w - n))
    }
}

fn button(x: i32, y: i32, w: i32, title: &str, cmd: u16) -> Button {
    Button::new(Rect::new(x, y, x + w, y + 2), title, cmd, bf::NORMAL)
}

/// Строка ввода с надписью слева в строке `y`: надпись с `lx`, ввод с `x` шириной `w`
/// (с кнопкой списка, если есть `combo`).
fn field(d: &mut Dialog, (lx, x, y): (i32, i32, i32), w: i32, label: &str, text: &str, combo: Option<&[&str]>) -> ViewId {
    let iw = if combo.is_some() { w - 3 } else { w };
    let mut il = InputLine::new(Rect::new(x, y, x + iw, y + 1), 128);
    il.set_text(text);
    let id = d.add(il);
    if let Some(items) = combo {
        d.add(Combo::new(Rect::new(x + iw, y, x + iw + 3, y + 1), id, cbx::NO_TRANSFER, items));
    }
    d.add(Label::new(Rect::new(lx, y, x, y + 1), label, Some(id)));
    id
}

fn info(owner: ViewId, msg: &str, ctx: &mut Ctx) {
    let d = build_message_box(Rect::new(0, 0, 54, 10), msg, mf::ERROR | mf::OK_BUTTON);
    ctx.exec(Box::new(d), Some(owner), TAG_INFO);
}

fn list_cursor(d: &Dialog, id: ViewId) -> usize {
    d.win.group.find::<ListBox>(id).map(|l| l.focused).unwrap_or(0)
}

fn list_refresh(d: &mut Dialog, id: ViewId, items: Vec<String>, focus: Option<usize>) {
    let keep = focus.unwrap_or_else(|| list_cursor(d, id));
    let l = d.win.group.find_mut::<ListBox>(id).unwrap();
    l.set_items(items);
    let n = l.items.len();
    if n > 0 {
        l.focus_item(keep.min(n - 1));
    }
}

/// Клавиши списка: Enter — изменить, Ins — добавить, Del — удалить,
/// Ctrl+↑ / Ctrl+↓ — порядок.
fn list_key(ev: &Event, list_focused: bool) -> Option<u16> {
    let Event::KeyDown(k) = ev else { return None };
    if !list_focused {
        return None;
    }
    match (k.mods, k.key) {
        (Mods::NONE, Key::Enter) => Some(CM_LE_EDIT),
        (Mods::NONE, Key::Ins) => Some(CM_LE_ADD),
        (Mods::NONE, Key::Del) => Some(CM_LE_DEL),
        (Mods::CTRL, Key::Up) => Some(CM_LE_UP),
        (Mods::CTRL, Key::Down) => Some(CM_LE_DOWN),
        _ => None,
    }
}

/// Кнопки списка справа: Добавить, Изменить, Удалить, Выше, Ниже.
fn list_buttons(d: &mut Dialog, x: i32, y: i32, edit: &str) {
    let w = 18;
    for (i, (t, c)) in [("~Д~обавить", CM_LE_ADD), (edit, CM_LE_EDIT), ("~У~далить", CM_LE_DEL), ("~В~ыше", CM_LE_UP), ("~Н~иже", CM_LE_DOWN)]
        .into_iter()
        .enumerate()
    {
        d.add(button(x, y + 2 * i as i32, w, t, c));
    }
}

// ======================================================================
// Поле
// ======================================================================

/// Виды полей в порядке переключателей.
const KINDS: [&str; 6] = ["~с~трока", "~ц~елое", "д~р~обное", "да/не~т~", "в~а~риант", "д~а~та"];

/// Индекс переключателя «вариант» и группа его поля.
const CHOICE: usize = 4;

/// Данные диалога поля → поле. Порядок: имя, подпись, вид, варианты,
/// флажки, ширина, длина, проверка.
pub fn field_from_value(v: &Value) -> Result<DataField, String> {
    let l = v.as_list().unwrap_or(&[]);
    let s = |i: usize| l.get(i).and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let u = |i: usize| l.get(i).and_then(|x| x.as_u32()).unwrap_or(0);
    let options: Vec<String> = s(3).split([',', '|']).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    let kind = DataKind::from_tag(DataKind::TAGS.get(u(2) as usize).copied().unwrap_or("text"), options);
    let mut f = DataField::new(&s(0), &s(1), kind);
    f.required = u(4) & 1 != 0;
    let num = |i: usize, what: &str, max: i64| -> Result<i64, String> {
        let t = s(i);
        if t.is_empty() {
            return Ok(0);
        }
        t.parse::<i64>().ok().filter(|n| (0..=max).contains(n)).ok_or_else(|| format!("{what} — число от 0 до {max}."))
    };
    f.width = num(5, "Ширина столбца", 200)? as i32;
    f.max_len = num(6, "Длина", 4096)?;
    f.check = s(7);
    Ok(f)
}

/// Поле → данные диалога.
pub fn field_to_value(f: &DataField) -> Value {
    let kind = DataKind::TAGS.iter().position(|t| *t == f.kind.tag()).unwrap_or(0) as u32;
    let options = if let DataKind::Choice(o) = &f.kind { o.join(", ") } else { String::new() };
    let num = |n: i64| if n > 0 { n.to_string() } else { String::new() };
    Value::List(vec![
        Value::Str(f.name.clone()),
        Value::Str(f.title.clone()),
        Value::U32(kind),
        Value::Str(options),
        Value::U32(u32::from(f.required)),
        Value::Str(num(f.width as i64)),
        Value::Str(num(f.max_len)),
        Value::Str(f.check.clone()),
    ])
}

/// Проверить поле: замечания таблицы о нём и повтор имени среди `others`.
fn check_field(f: &DataField, others: &[String]) -> Result<(), String> {
    if others.contains(&f.name) {
        return Err(format!("Поле «{}» уже есть в таблице.", f.name));
    }
    let mut t = DataTable::new("t", "t");
    t.fields.push(f.clone());
    match t.check(&[]).first() {
        // «таблица «t», поле «x»: …» → только суть.
        Some(w) => Err(w.split_once(": ").map(|(_, m)| m).unwrap_or(w).to_string()),
        None => Ok(()),
    }
}

/// Диалог поля; `others` — имена остальных полей таблицы.
fn field_dialog(f: &DataField, new: bool, others: Vec<String>) -> ItemDialog {
    let mut d = Dialog::centered(66, 21, if new { "Новое поле" } else { "Поле" });
    d.win.group.vs.help_ctx = HC_DATA;
    let first = field(&mut d, (2, 18, 2), 20, "~И~мя", &f.name, None);
    field(&mut d, (2, 18, 3), 32, "~П~одпись", &f.title, None);
    let rb = d.add(RadioButtons::radio_buttons(Rect::new(18, 5, 52, 8), &KINDS));
    d.add(Label::new(Rect::new(2, 5, 18, 6), "~В~ид", Some(rb)));
    let start = d.win.group.children.len();
    field(&mut d, (2, 18, 9), 44, "Вариант~ы~", "", None);
    let choice: Vec<ViewId> = d.win.group.children[start..].iter().map(|v| v.vs().id).collect();
    d.add(CheckBoxes::check_boxes(Rect::new(18, 10, 44, 11), &["~О~бязательное"]));
    field(&mut d, (2, 18, 11), 6, "Ш~и~рина", "", None);
    field(&mut d, (28, 36, 11), 6, "Д~л~ина", "", None);
    field(&mut d, (2, 18, 12), 32, "Пр~о~верка", "", None);
    d.add(StaticText::new(Rect::new(3, 13, 64, 14), "Подпись: ~Н~аименование — буква в тильдах выбирается Alt."));
    d.add(StaticText::new(Rect::new(3, 14, 64, 15), "Варианты через запятую. Ширина и длина: пусто — сами."));
    d.add(StaticText::new(Rect::new(3, 15, 64, 16), "Проверка: picture:###-####, range:0..100, filter:0123456789,"));
    d.add(StaticText::new(Rect::new(3, 16, 64, 17), "lookup:шт|кг|л. Подробнее — F1."));
    crate::dialogs::action_cancel(&mut d, 18, if new { "Добавить" } else { "Сохранить" });
    d.select(first);
    // Группа i видна при выборе варианта i + 1: варианты — у «варианта».
    let mut groups = vec![Vec::new(); CHOICE - 1];
    groups.push(choice);
    let mut dialog = ItemDialog::new(d, Box::new(move |v| field_from_value(v).and_then(|f| check_field(&f, &others))), Some((rb, groups)));
    dialog.set_data(&field_to_value(f));
    dialog
}

// ======================================================================
// Таблица
// ======================================================================

/// Диалог таблицы: свойства и список полей.
pub struct TableEditor {
    pub dlg: Dialog,
    list_id: ViewId,
    /// Строки ввода: имя, заголовок, файл, номер окна, форма правки.
    inputs: [ViewId; 5],
    /// Флажок «добавить в меню» (только у новой таблицы).
    menu_box: Option<ViewId>,
    error: ViewId,
    /// Рабочая копия; свойства из строк ввода — в [`TableEditor::result`].
    pub table: DataTable,
    /// Имена остальных таблиц проекта (имя не должно совпасть).
    others: Vec<String>,
    /// Правка поля: номер и новое ли.
    pending: Option<(usize, bool)>,
    /// Формы проекта (для выбора формы правки).
    forms: Vec<Form>,
    /// Форма правки, созданная кнопкой «Создать форму» (запишется при
    /// сохранении проекта).
    pub new_form: Option<Form>,
}

impl TableEditor {
    pub fn new(t: &DataTable, new: bool, others: &[String], forms: &[Form]) -> Self {
        let mut d = Dialog::centered(76, 25, if new { "Новая таблица данных" } else { "Таблица данных" });
        d.win.group.vs.help_ctx = HC_DATA;
        let name = field(&mut d, (2, 16, 2), 20, "~И~мя", &t.name, None);
        let title = field(&mut d, (2, 16, 3), 36, "~З~аголовок", &t.title, None);
        let stem = if t.name.is_empty() { "имя".to_string() } else { t.name.clone() };
        let (json, db) = (format!("data/{stem}.json"), format!("data/{stem}.db"));
        let file = field(&mut d, (2, 16, 4), 30, "~Ф~айл", &t.file, Some(&[json.as_str(), db.as_str()]));
        let number = field(&mut d, (40, 54, 2), 4, "Номер ~о~кна", &t.number.to_string(), None);
        let dialogs: Vec<&str> = forms.iter().filter(|f| f.class == FormClass::Dialog).map(|f| f.name.as_str()).collect();
        let editor = if let DataEditor::Form(f) = &t.editor { f.as_str() } else { "" };
        let form = field(&mut d, (2, 16, 5), 30, "Фо~р~ма правки", editor, Some(&dialogs));
        d.add(button(50, 4, 22, "Создать фор~м~у", CM_DE_FORM));
        d.add(button(59, 2, 16, "~Т~ест диалога", CM_DE_PREVIEW));
        d.add(StaticText::new(Rect::new(3, 6, 74, 7), "Форма: пусто — автодиалог. Файл .json или .db — от каталога данных."));
        let sb = d.add(ScrollBar::new(Rect::new(53, 9, 54, 19)));
        let list = d.add(ListBox::new(Rect::new(2, 9, 53, 19), 1, Some(sb)));
        d.add(Label::new(Rect::new(2, 8, 30, 9), "~П~оля:", Some(list)));
        list_buttons(&mut d, 56, 9, "Изм~е~нить");
        let menu_box = new.then(|| d.add(CheckBoxes::check_boxes(Rect::new(2, 19, 60, 20), &["~С~оздать команду, пункт меню и клавиши Ins/Del"])));
        if let Some(id) = menu_box {
            d.win.group.find_mut::<CheckBoxes>(id).unwrap().value = 1;
        }
        let error = d.add(StaticText::new(Rect::new(3, 20, 74, 22), ""));
        d.add(Button::new(Rect::new(22, 22, 38, 24), "Со~х~ранить", cm::OK, bf::DEFAULT));
        d.add(Button::new(Rect::new(40, 22, 54, 24), "Отмена", cm::CANCEL, bf::NORMAL));
        d.add(Relay::new(list, CM_LE_EDIT));
        d.select(name);
        let mut e = TableEditor {
            dlg: d,
            list_id: list,
            inputs: [name, title, file, number, form],
            menu_box,
            error,
            table: t.clone(),
            others: others.to_vec(),
            pending: None,
            forms: forms.to_vec(),
            new_form: None,
        };
        e.refresh(Some(0));
        e
    }

    fn input(&self, i: usize) -> String {
        self.dlg.win.group.find::<InputLine>(self.inputs[i]).map(|l| l.text().trim().to_string()).unwrap_or_default()
    }

    /// Нужно ли подключить новую таблицу к меню и строке состояния.
    pub fn add_menu(&self) -> bool {
        self.menu_box.and_then(|id| self.dlg.win.group.find::<CheckBoxes>(id)).is_some_and(|c| c.value & 1 != 0)
    }

    /// Таблица со свойствами из строк ввода (пустой файл — по имени).
    pub fn result(&self) -> Result<DataTable, String> {
        let mut t = self.table.clone();
        t.name = self.input(0);
        t.title = self.input(1);
        t.file = self.input(2);
        if t.file.is_empty() || t.file == "data/имя.json" {
            t.file = format!("data/{}.json", t.name);
        }
        let n = self.input(3);
        t.number =
            if n.is_empty() { 0 } else { n.parse::<i16>().ok().filter(|n| (0..=9).contains(n)).ok_or("Номер окна — от 0 до 9.")? };
        if t.title.is_empty() {
            return Err("Нужен заголовок окна таблицы.".into());
        }
        if self.others.contains(&t.name) {
            return Err(format!("Таблица «{}» уже есть в проекте.", t.name));
        }
        // Форма правки: есть в проекте (или только что создана) и диалог.
        // Соответствие её элементов полям — замечание проверки модели.
        let form = self.input(4);
        t.editor = if form.is_empty() || form == "auto" { DataEditor::Auto } else { DataEditor::Form(form.clone()) };
        if let DataEditor::Form(f) = &t.editor {
            let created = self.new_form.as_ref().is_some_and(|n| &n.name == f);
            match self.forms.iter().find(|x| &x.name == f) {
                _ if created => {}
                None => return Err(format!("В проекте нет формы «{f}».")),
                Some(x) if x.class != FormClass::Dialog => return Err(format!("Форма «{f}» — окно, а нужна форма-диалог.")),
                _ => {}
            }
        }
        let mut probe = t.clone();
        probe.editor = DataEditor::Auto;
        if let Some(w) = probe.check(&[]).first() {
            return Err(w.split_once(": ").map(|(_, m)| m).unwrap_or(w).to_string() + ".");
        }
        Ok(t)
    }

    fn set_error(&mut self, text: &str) {
        let t = self.dlg.win.group.find_mut::<StaticText>(self.error).unwrap();
        t.text = text.to_string();
    }

    /// «Тест диалога»: автодиалог новой записи — как в программе, с
    /// проверками полей; введённое никуда не сохраняется.
    fn preview(&mut self, ctx: &mut Ctx) {
        if self.table.fields.is_empty() {
            return self.set_error("Сначала добавьте поля.");
        }
        let mut probe = self.table.clone();
        probe.name = self.input(0);
        let title = format!("{}: новая запись (тест)", self.input(1));
        let schema = crate::datarun::schema_of(&probe);
        let d = tvision::mvc::record_dialog(&schema, &schema.new_record(), &title);
        ctx.exec(Box::new(flat(d)), Some(self.dlg.id()), TAG_INFO);
    }

    /// «Создать форму правки»: форма-диалог по полям таблицы.
    fn make_form(&mut self) {
        let mut probe = self.table.clone();
        probe.name = self.input(0);
        probe.title = self.input(1);
        let name = probe.edit_form_name();
        let msg = if !crate::model::is_ident(&probe.name) {
            "Сначала задайте имя таблицы.".to_string()
        } else if probe.fields.is_empty() {
            "Сначала добавьте поля.".to_string()
        } else if self.forms.iter().any(|f| f.name == name) {
            format!("Форма «{name}» уже есть в проекте — выберите её в поле «Форма правки».")
        } else {
            self.new_form = Some(probe.edit_form());
            let id = self.inputs[4];
            if let Some(l) = self.dlg.win.group.find_mut::<InputLine>(id) {
                l.set_text(&name);
            }
            format!("Форма «{name}» будет создана при сохранении; её вид меняется в дизайнере.")
        };
        self.set_error(&msg);
    }

    fn display(f: &DataField) -> String {
        let flag = if f.required { "обяз." } else { "" };
        format!("{} {} {} {}", pad(&f.name, 12), pad(f.kind.title(), 8), pad(&f.plain_title(), 20), flag)
    }

    fn refresh(&mut self, focus: Option<usize>) {
        let items = self.table.fields.iter().map(Self::display).collect();
        list_refresh(&mut self.dlg, self.list_id, items, focus);
    }

    fn start_edit(&mut self, index: usize, new: bool, ctx: &mut Ctx) {
        if !new && index >= self.table.fields.len() {
            return;
        }
        let f = if new { DataField::new("", "", DataKind::Text) } else { self.table.fields[index].clone() };
        let others = self.table.fields.iter().enumerate().filter(|(i, _)| new || *i != index).map(|(_, f)| f.name.clone()).collect();
        self.pending = Some((index, new));
        ctx.exec(Box::new(flat(field_dialog(&f, new, others))), Some(self.dlg.id()), TAG_EDIT);
    }

    fn command(&mut self, c: u16, ctx: &mut Ctx) -> bool {
        let i = list_cursor(&self.dlg, self.list_id);
        let n = self.table.fields.len();
        match c {
            CM_LE_ADD => self.start_edit(i, true, ctx),
            CM_LE_EDIT => self.start_edit(i, false, ctx),
            CM_LE_DEL if n > 0 => {
                self.table.fields.remove(i);
                self.refresh(Some(i));
            }
            CM_LE_UP | CM_LE_DOWN if n > 1 => {
                let j = if c == CM_LE_UP { i.checked_sub(1) } else { Some(i + 1).filter(|&j| j < n) };
                if let Some(j) = j {
                    self.table.fields.swap(i, j);
                    self.refresh(Some(j));
                }
            }
            CM_DE_FORM => self.make_form(),
            CM_DE_PREVIEW => self.preview(ctx),
            c if (CM_LE_ADD..=CM_LE_DOWN).contains(&c) => {}
            _ => return false,
        }
        true
    }
}

impl View for TableEditor {
    tvision::impl_group_basics!(dlg.win.group);

    fn as_window(&self) -> Option<&Window> {
        Some(&self.dlg.win)
    }

    fn draw(&self, dc: &mut DrawCtx) {
        self.dlg.draw(dc);
    }

    fn palette(&self) -> &'static [u8] {
        self.dlg.palette()
    }

    fn set_state(&mut self, flag: u16, enable: bool) {
        self.dlg.set_state(flag, enable);
    }

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        let focused = self.dlg.win.group.current_view().map(|v| v.vs().id) == Some(self.list_id);
        let c = list_key(ev, focused).or_else(|| ev.command());
        if let Some(c) = c {
            if self.command(c, ctx) {
                ev.clear();
                return;
            }
        }
        self.dlg.handle_event(ev, ctx);
    }

    fn exec_result(&mut self, tag: u16, command: u16, view: Box<dyn View>, _ctx: &mut Ctx) {
        if tag != TAG_EDIT {
            return;
        }
        let Some((index, new)) = self.pending.take() else { return };
        if command != cm::OK {
            return;
        }
        // Диалог уже проверил данные: ошибка здесь невозможна.
        let Ok(f) = field_from_value(&view.get_data()) else { return };
        if new {
            let at = if self.table.fields.is_empty() { 0 } else { (index + 1).min(self.table.fields.len()) };
            self.table.fields.insert(at, f);
            self.refresh(Some(at));
        } else {
            self.table.fields[index] = f;
            self.refresh(Some(index));
        }
    }

    fn valid(&mut self, command: u16, ctx: &mut Ctx) -> bool {
        if command == cm::OK {
            if let Err(e) = self.result() {
                self.set_error(&e);
                return false;
            }
        }
        self.dlg.valid(command, ctx)
    }

    fn size_limits(&self, owner_size: Point) -> (Point, Point) {
        self.dlg.size_limits(owner_size)
    }
}

// ======================================================================
// Список таблиц
// ======================================================================

/// Проект → Данные…: таблицы данных проекта.
pub struct TablesEditor {
    pub dlg: Dialog,
    list_id: ViewId,
    /// Рабочие копии таблиц и каркаса (команды, меню, строка состояния).
    pub tables: Vec<DataTable>,
    pub app: AppModel,
    pending: Option<(usize, bool)>,
    /// Формы проекта и созданные здесь формы правки (их надо записать).
    forms: Vec<Form>,
    pub new_forms: Vec<Form>,
}

impl TablesEditor {
    pub fn new(tables: &[DataTable], app: &AppModel, forms: &[Form]) -> Self {
        let mut d = Dialog::centered(76, 20, "Таблицы данных");
        d.win.group.vs.help_ctx = HC_DATA;
        let sb = d.add(ScrollBar::new(Rect::new(53, 2, 54, 15)));
        let list = d.add(ListBox::new(Rect::new(2, 2, 53, 15), 1, Some(sb)));
        d.add(Label::new(Rect::new(2, 1, 30, 2), "~Т~аблицы:", Some(list)));
        list_buttons(&mut d, 56, 2, "~И~зменить");
        d.add(StaticText::new(Rect::new(3, 15, 74, 16), "Окно таблицы со списком записей и правкой — в коде ui::data."));
        d.add(Button::new(Rect::new(22, 17, 38, 19), "Со~х~ранить", cm::OK, bf::DEFAULT));
        d.add(Button::new(Rect::new(40, 17, 54, 19), "Отмена", cm::CANCEL, bf::NORMAL));
        d.add(Relay::new(list, CM_LE_EDIT));
        d.select(list);
        let mut e = TablesEditor {
            dlg: d,
            list_id: list,
            tables: tables.to_vec(),
            app: app.clone(),
            pending: None,
            forms: forms.to_vec(),
            new_forms: Vec::new(),
        };
        e.refresh(Some(0));
        e
    }

    /// Поставить курсор на таблицу `name`.
    pub fn focus(&mut self, name: &str) {
        if let Some(i) = self.tables.iter().position(|t| t.name == name) {
            self.refresh(Some(i));
        }
    }

    fn display(t: &DataTable) -> String {
        format!("{} {} {} ({} п.)", pad(&t.name, 10), pad(&t.title, 14), pad(&t.file, 17), t.fields.len())
    }

    fn refresh(&mut self, focus: Option<usize>) {
        let items = self.tables.iter().map(Self::display).collect();
        list_refresh(&mut self.dlg, self.list_id, items, focus);
    }

    /// Диалог таблицы для правки (или новой таблицы).
    pub fn table_dialog(&self, index: usize, new: bool) -> TableEditor {
        let t = if new { DataTable { file: String::new(), ..DataTable::new("", "") } } else { self.tables[index].clone() };
        let others: Vec<String> = self.tables.iter().enumerate().filter(|(i, _)| new || *i != index).map(|(_, t)| t.name.clone()).collect();
        let forms: Vec<Form> = self.forms.iter().chain(&self.new_forms).cloned().collect();
        TableEditor::new(&t, new, &others, &forms)
    }

    /// Применить итог диалога таблицы (и созданную в нём форму правки,
    /// если таблица на неё ссылается).
    pub fn apply(&mut self, index: usize, new: bool, t: DataTable, add_menu: bool, form: Option<Form>) {
        if let Some(f) = form.filter(|f| t.editor == DataEditor::Form(f.name.clone())) {
            self.new_forms.retain(|x| x.name != f.name);
            self.new_forms.push(f);
        }
        if new {
            let at = if self.tables.is_empty() { 0 } else { (index + 1).min(self.tables.len()) };
            if add_menu {
                self.app.add_table_ui(&t);
            }
            self.tables.insert(at, t);
            self.refresh(Some(at));
        } else {
            let old = std::mem::replace(&mut self.tables[index], t);
            let new_name = self.tables[index].name.clone();
            if old.name != new_name {
                for c in self.app.commands.iter_mut() {
                    if c.action == crate::model::Action::Table(old.name.clone()) {
                        c.action = crate::model::Action::Table(new_name.clone());
                    }
                }
            }
            self.refresh(Some(index));
        }
    }

    fn command(&mut self, c: u16, ctx: &mut Ctx) -> bool {
        let i = list_cursor(&self.dlg, self.list_id);
        let n = self.tables.len();
        match c {
            CM_LE_ADD | CM_LE_EDIT => {
                let new = c == CM_LE_ADD;
                if !new && i >= n {
                    return true;
                }
                let d = self.table_dialog(i, new);
                self.pending = Some((i, new));
                ctx.exec(Box::new(flat(d)), Some(self.dlg.id()), TAG_EDIT);
            }
            CM_LE_DEL if n > 0 => {
                // Вместе с таблицей уходят её команды, пункты меню и клавиши.
                let t = self.tables.remove(i);
                self.app.remove_table_ui(&t.name, self.tables.is_empty());
                self.refresh(Some(i));
            }
            CM_LE_UP | CM_LE_DOWN if n > 1 => {
                let j = if c == CM_LE_UP { i.checked_sub(1) } else { Some(i + 1).filter(|&j| j < n) };
                if let Some(j) = j {
                    self.tables.swap(i, j);
                    self.refresh(Some(j));
                }
            }
            c if (CM_LE_ADD..=CM_LE_DOWN).contains(&c) => {}
            _ => return false,
        }
        true
    }
}

impl View for TablesEditor {
    tvision::impl_group_basics!(dlg.win.group);

    fn as_window(&self) -> Option<&Window> {
        Some(&self.dlg.win)
    }

    fn draw(&self, dc: &mut DrawCtx) {
        self.dlg.draw(dc);
    }

    fn palette(&self) -> &'static [u8] {
        self.dlg.palette()
    }

    fn set_state(&mut self, flag: u16, enable: bool) {
        self.dlg.set_state(flag, enable);
    }

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        let focused = self.dlg.win.group.current_view().map(|v| v.vs().id) == Some(self.list_id);
        let c = list_key(ev, focused).or_else(|| ev.command());
        if let Some(c) = c {
            if self.command(c, ctx) {
                ev.clear();
                return;
            }
        }
        self.dlg.handle_event(ev, ctx);
    }

    fn exec_result(&mut self, tag: u16, command: u16, view: Box<dyn View>, ctx: &mut Ctx) {
        if tag != TAG_EDIT {
            return;
        }
        let Some((index, new)) = self.pending.take() else { return };
        if command != cm::OK {
            return;
        }
        let Some(ed) = view.as_any().downcast_ref::<TableEditor>() else { return };
        match ed.result() {
            Ok(t) => self.apply(index, new, t, ed.add_menu(), ed.new_form.clone()),
            Err(e) => info(self.dlg.id(), &format!("\x03{e}"), ctx),
        }
    }

    fn valid(&mut self, command: u16, ctx: &mut Ctx) -> bool {
        self.dlg.valid(command, ctx)
    }

    fn size_limits(&self, owner_size: Point) -> (Point, Point) {
        self.dlg.size_limits(owner_size)
    }
}

#[cfg(test)]
mod tests;
