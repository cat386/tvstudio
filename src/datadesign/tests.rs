use super::*;
use crate::model::{Action, MenuNode};

fn goods() -> DataTable {
    let mut t = DataTable::new("goods", "Товары");
    t.fields.push(DataField::new("name", "~Н~аименование", DataKind::Text));
    t
}

#[test]
fn field_value_round_trip() {
    let mut f = DataField::new("unit", "~Е~д.", DataKind::Choice(vec!["шт".into(), "кг".into()]));
    (f.required, f.width, f.max_len, f.check) = (true, 6, 4, "lookup:шт|кг".into());
    assert_eq!(field_from_value(&field_to_value(&f)).unwrap(), f);
    let d = DataField::new("since", "Дата", DataKind::Date);
    assert_eq!(field_from_value(&field_to_value(&d)).unwrap(), d);
    // Варианты — через запятую или |; пустые отбрасываются.
    let mut v = field_to_value(&f);
    if let Value::List(l) = &mut v {
        l[3] = Value::Str("a | b,, c".into());
        l[5] = Value::Str("x".into());
    }
    assert!(field_from_value(&v).unwrap_err().contains("Ширина"));
}

#[test]
fn field_checks_name_title_options_and_validator() {
    let ok = DataField::new("qty", "Кол-во", DataKind::Int);
    assert!(check_field(&ok, &["name".into()]).is_ok());
    assert!(check_field(&ok, &["qty".into()]).unwrap_err().contains("уже есть"));
    let err = |f: DataField| check_field(&f, &[]).unwrap_err();
    assert!(err(DataField::new("id", "Ключ", DataKind::Int)).contains("id"));
    assert!(err(DataField::new("9x", "X", DataKind::Int)).contains("идентификатор"));
    assert!(err(DataField::new("x", "", DataKind::Int)).contains("подпись"));
    assert!(err(DataField::new("x", "X", DataKind::Choice(vec![]))).contains("пунктов"));
    let mut bad = ok.clone();
    bad.check = "range:a..b".into();
    assert!(err(bad).contains("проверка"));
}

#[test]
fn table_editor_result_defaults_and_errors() {
    let mut t = goods();
    t.file.clear();
    let e = TableEditor::new(&t, true, &[], &[]);
    let r = e.result().unwrap();
    assert_eq!(r.file, "data/goods.json");
    assert!(e.add_menu(), "новой таблице флажок «создать команду» включён");
    assert!(!TableEditor::new(&goods(), false, &[], &[]).add_menu());
    assert!(TableEditor::new(&goods(), true, &["goods".into()], &[]).result().unwrap_err().contains("уже есть"));
    let mut empty = goods();
    empty.fields.clear();
    assert!(TableEditor::new(&empty, false, &[], &[]).result().unwrap_err().contains("нет ни одного поля"));
    let mut bad = goods();
    bad.file = "goods.txt".into();
    assert!(TableEditor::new(&bad, false, &[], &[]).result().unwrap_err().contains(".json"));
}

#[test]
fn tables_editor_add_rename_delete_keep_app_in_step() {
    let app = AppModel::starter("Склад");
    let mut e = TablesEditor::new(&[], &app, &[]);
    e.apply(0, true, goods(), true, None);
    assert_eq!(e.tables.len(), 1);
    assert!(e.app.commands.iter().any(|c| c.name == "OPEN_GOODS" && c.action == Action::Table("goods".into())));
    // Переименование таблицы — в действии команды.
    let mut renamed = goods();
    renamed.name = "items".into();
    e.apply(0, false, renamed, false, None);
    assert!(e.app.commands.iter().any(|c| c.action == Action::Table("items".into())));
    // Удаление убирает команду, «Справочники» и клавиши записей.
    e.tables.remove(0);
    e.app.remove_table_ui("items", true);
    assert_eq!(e.app, app);
    assert!(!e.app.menu.iter().any(|m| matches!(m, MenuNode::Sub { title, .. } if title.contains("Справочники"))));
}
