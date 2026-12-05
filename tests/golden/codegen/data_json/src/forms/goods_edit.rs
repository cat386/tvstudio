// Сгенерировано TV Studio. Не редактируйте: файл перезаписывается.
// @tvstudio-digest: 3806c0b6701bf360
//! Форма «Товары: запись» — источник `forms/goods_edit.tvf` (меняйте её в дизайнере).
#![allow(dead_code, unused_imports, unused_mut, unused_variables)]

use tvision::*;

use crate::ui::cmd;

/// Данные формы — то, чем диалог обменивается с программой
/// (`set_data`/`get_data`). Порядок полей = порядок элементов.
#[derive(Clone, Debug, PartialEq)]
pub struct GoodsEditData {
    /// Строка ввода «name».
    pub name: String,
    /// Строка ввода «sku».
    pub sku: String,
    /// Строка ввода «qty».
    pub qty: String,
    /// Строка ввода «price».
    pub price: String,
    /// Переключатели «unit».
    pub unit: u32,
    /// Флажки «order».
    pub order: u32,
}

impl Default for GoodsEditData {
    /// Начальные значения — как на форме в дизайнере.
    fn default() -> Self {
        Self {
            name: "".to_string(),
            sku: "".to_string(),
            qty: "".to_string(),
            price: "".to_string(),
            unit: 0,
            order: 0,
        }
    }
}

impl GoodsEditData {
    /// Данные → значение для `Dialog::set_data`.
    pub fn to_value(&self) -> Value {
        Value::List(vec![
            Value::Str(self.name.clone()),
            Value::Str(self.sku.clone()),
            Value::Str(self.qty.clone()),
            Value::Str(self.price.clone()),
            Value::U32(self.unit),
            Value::U32(self.order),
        ])
    }

    /// Значение из `Dialog::get_data` → данные.
    pub fn from_value(v: &Value) -> Self {
        let mut d = Self::default();
        let mut it = v.as_list().unwrap_or(&[]).iter();
        if let Some(Value::Str(x)) = it.next() {
            d.name = x.clone();
        }
        if let Some(Value::Str(x)) = it.next() {
            d.sku = x.clone();
        }
        if let Some(Value::Str(x)) = it.next() {
            d.qty = x.clone();
        }
        if let Some(Value::Str(x)) = it.next() {
            d.price = x.clone();
        }
        if let Some(Value::U32(x)) = it.next() {
            d.unit = *x;
        }
        if let Some(Value::U32(x)) = it.next() {
            d.order = *x;
        }
        d
    }
}

/// id элементов построенного диалога (для доступа из своего кода:
/// `dialog.win.group.find_mut::<InputLine>(ids.name)`).
#[derive(Clone, Copy, Debug)]
pub struct GoodsEditIds {
    pub lbl_name: ViewId,
    pub name: ViewId,
    pub lbl_sku: ViewId,
    pub sku: ViewId,
    pub lbl_qty: ViewId,
    pub qty: ViewId,
    pub lbl_price: ViewId,
    pub price: ViewId,
    pub lbl_unit: ViewId,
    pub unit: ViewId,
    pub order: ViewId,
    pub ok: ViewId,
    pub cancel: ViewId,
}

/// Построить диалог «Товары: запись».
pub fn build() -> (Dialog, GoodsEditIds) {
    let mut d = Dialog::new(Rect::new(10, 3, 60, 17), "Товары: запись");
    d.win.group.vs.options |= of::CENTERED;
    // Строка ввода «name»
    let name = d.add(InputLine::new(Rect::new(17, 2, 47, 3), 80));
    // Строка ввода «sku»
    let sku = {
        let mut v = InputLine::new(Rect::new(17, 3, 29, 4), 100);
        v.validator = Some(Box::new(PictureValidator::new("###-####", true)));
        d.add(v)
    };
    // Строка ввода «qty»
    let qty = {
        let mut v = InputLine::new(Rect::new(17, 4, 27, 5), 20);
        v.validator = Some(Box::new(RangeValidator::new(0, 100000)));
        d.add(v)
    };
    // Строка ввода «price»
    let price = {
        let mut v = InputLine::new(Rect::new(17, 5, 29, 6), 30);
        v.validator = Some(Box::new(FilterValidator::new("-0123456789.,")));
        d.add(v)
    };
    // Переключатели «unit»
    let unit = d.add(Cluster::radio_buttons(Rect::new(17, 6, 25, 9), &["шт", "кг", "л"]));
    // Флажки «order»
    let order = d.add(Cluster::check_boxes(Rect::new(17, 9, 32, 10), &["Под ~з~аказ"]));
    // Кнопка «ok»
    let ok = d.add(Button::new(Rect::new(12, 11, 24, 13), "O~K~", cm::OK, bf::DEFAULT));
    // Кнопка «cancel»
    let cancel = d.add(Button::new(Rect::new(26, 11, 38, 13), "Отмена", cm::CANCEL, bf::NORMAL));
    // Метка «lbl_name»
    let lbl_name = d.add(Label::new(Rect::new(2, 2, 16, 3), "~Н~аименование", Some(name)));
    // Метка «lbl_sku»
    let lbl_sku = d.add(Label::new(Rect::new(2, 3, 16, 4), "~А~ртикул", Some(sku)));
    // Метка «lbl_qty»
    let lbl_qty = d.add(Label::new(Rect::new(2, 4, 16, 5), "К~о~л-во", Some(qty)));
    // Метка «lbl_price»
    let lbl_price = d.add(Label::new(Rect::new(2, 5, 16, 6), "~Ц~ена", Some(price)));
    // Метка «lbl_unit»
    let lbl_unit = d.add(Label::new(Rect::new(2, 6, 16, 7), "~Е~д.", Some(unit)));
    (d, GoodsEditIds { lbl_name, name, lbl_sku, sku, lbl_qty, qty, lbl_price, price, lbl_unit, unit, order, ok, cancel })
}

/// Показать форму модально. `data` заносятся в диалог, а если диалог
/// закрыт не «Отменой», читаются обратно. Возвращает команду закрытия.
pub fn run(app: &mut Program, data: &mut GoodsEditData) -> u16 {
    let (mut d, _ids) = build();
    d.set_data(&data.to_value());
    let (command, d) = app.exec_dialog(d);
    if command != cm::CANCEL {
        *data = GoodsEditData::from_value(&d.get_data());
    }
    command
}
