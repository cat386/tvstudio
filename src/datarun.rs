//! Записи таблиц данных прямо в студии («Мастер данных», этап 5).
//!
//! [`schema_of`] строит схему `tvision::mvc` по таблице модели — ту же, что
//! генерирует `codegen::data_rs`, включая проверки полей. [`DataWindow`] —
//! окно записей файла данных проекта: посмотреть, добавить, изменить и
//! удалить записи, не собирая программу.
//!
//! Таблицы `.db` (SQLite) открываются, если студия собрана с признаком
//! `sqlite` (по умолчанию).
//!
//! Номера команд записей tvision-rs (180–182) в студии заняты вставкой
//! элементов дизайнера, поэтому окно переводит Ins / Enter / Del в свои
//! команды `CM_DATA_*`, а правку ведёт [`crate::ide::Ide`].

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use tvision::mvc::*;
use tvision::*;

use crate::cmds::*;
use crate::model::{DataKind, DataTable};

// ======================================================================
// Проверки полей: функции `fn(&str) -> bool` из пула
// ======================================================================

/// Сколько разных проверок может быть у открытых таблиц.
const SLOTS: usize = 64;

thread_local! {
    /// Описание проверки каждой занятой ячейки пула: `date`, `date+<проверка>`
    /// или проверка как у строки ввода (`picture:…`, `range:…`…).
    static CHECKS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Дата в виде ГГГГ-ММ-ДД (как в сгенерированном коде).
pub fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| s.get(r).and_then(|x| x.parse::<u32>().ok());
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else { return false };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d)
}

fn check_spec(spec: &str, s: &str) -> bool {
    let (date, rest) = match spec.strip_prefix("date") {
        Some(r) => (true, r.strip_prefix('+').unwrap_or(r)),
        None => (false, spec),
    };
    if date && !is_date(s) {
        return false;
    }
    rest.is_empty() || crate::builder::make_validator(rest).is_none_or(|v| v.is_valid(s))
}

fn run_check(slot: usize, s: &str) -> bool {
    CHECKS.with(|c| c.borrow().get(slot).is_none_or(|spec| check_spec(spec, s)))
}

macro_rules! slots {
    ($($n:literal)*) => {
        [$({
            fn f(s: &str) -> bool {
                run_check($n, s)
            }
            f as fn(&str) -> bool
        }),*]
    };
}

static FNS: [fn(&str) -> bool; SLOTS] = slots!(
    0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31
    32 33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62 63
);

/// Функция проверки по описанию (одинаковые описания делят ячейку).
/// `None` — пул исчерпан: поле останется без проверки.
fn check_fn(spec: &str) -> Option<fn(&str) -> bool> {
    CHECKS.with(|c| {
        let mut c = c.borrow_mut();
        let i = match c.iter().position(|x| x == spec) {
            Some(i) => i,
            None if c.len() < SLOTS => {
                c.push(spec.to_string());
                c.len() - 1
            }
            None => return None,
        };
        Some(FNS[i])
    })
}

/// Схема записи таблицы — та же, что в сгенерированном `ui/data.rs`.
pub fn schema_of(t: &DataTable) -> Schema {
    let fields = t
        .fields
        .iter()
        .map(|f| {
            let mut x = match &f.kind {
                DataKind::Text | DataKind::Date => Field::text(&f.name, &f.title),
                DataKind::Int => Field::int(&f.name, &f.title),
                DataKind::Real => Field::real(&f.name, &f.title),
                DataKind::Bool => Field::bool(&f.name, &f.title),
                DataKind::Choice(o) => {
                    let items: Vec<&str> = o.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
                    Field::choice(&f.name, &f.title, &items)
                }
            };
            if f.required && !matches!(f.kind, DataKind::Choice(_)) {
                x = x.required();
            }
            if f.width > 0 || f.kind == DataKind::Date {
                x = x.width(f.column_width());
            }
            if f.max_len > 0 {
                x = x.max_len(f.max_len as usize);
            } else if f.kind == DataKind::Date {
                x = x.max_len(10);
            }
            let check = f.check.trim();
            let spec = match (f.kind == DataKind::Date, check.is_empty()) {
                (true, true) => "date".to_string(),
                (true, false) => format!("date+{check}"),
                (false, _) => check.to_string(),
            };
            if let (false, Some(msg)) = (spec.is_empty(), crate::codegen::check_message(f)) {
                if let Some(func) = check_fn(&spec) {
                    x = x.check(func, &msg);
                }
            }
            x
        })
        .collect();
    Schema::new(&t.name, fields)
}

/// Путь к файлу данных таблицы: относительный — от каталога проекта
/// (так его видит программа, запущенная из студии).
pub fn data_file(dir: &Path, t: &DataTable) -> PathBuf {
    let p = Path::new(t.file.trim());
    if p.is_relative() {
        dir.join(p)
    } else {
        p.to_path_buf()
    }
}

/// Открыть модель таблицы на её файле (каталог файла создаётся).
pub fn open_model(dir: &Path, t: &DataTable) -> Result<ModelRef, String> {
    let path = data_file(dir, t);
    if let Some(d) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {}", d.display(), e))?;
    }
    let storage = open_storage(&path).map_err(|e| {
        if t.is_sqlite() && !cfg!(feature = "sqlite") {
            format!(
                "Файл {} — база SQLite, а студия собрана без SQLite (--no-default-features): записи видны только в собранной программе.\n({e})",
                t.file.trim()
            )
        } else {
            e
        }
    })?;
    Ok(Model::open(schema_of(t), storage)?.into_ref())
}

// ======================================================================
// Окно записей
// ======================================================================

/// Окно записей таблицы: `ModelWindow`, у которого Ins / Enter / Del и
/// двойной щелчок становятся командами студии `CM_DATA_ADD/EDIT/DEL`.
pub struct DataWindow {
    pub inner: ModelWindow,
    /// Имя таблицы модели.
    pub table: String,
}

impl DataWindow {
    pub fn new(bounds: Rect, t: &DataTable, model: ModelRef) -> Self {
        let mut inner = ModelWindow::new(bounds, &format!("Записи: {}", t.title), model);
        inner.win.group.vs.help_ctx = HC_DATA_VIEW;
        inner.table_mut().vs.help_ctx = HC_DATA_VIEW;
        DataWindow { inner, table: t.name.clone() }
    }
}

impl View for DataWindow {
    tvision::impl_group_basics!(inner.win.group);

    fn as_window(&self) -> Option<&Window> {
        Some(&self.inner.win)
    }

    fn as_window_mut(&mut self) -> Option<&mut Window> {
        Some(&mut self.inner.win)
    }

    fn draw(&self, dc: &mut DrawCtx) {
        self.inner.draw(dc);
    }

    fn palette(&self) -> &'static [u8] {
        self.inner.palette()
    }

    fn set_state(&mut self, flag: u16, enable: bool) {
        self.inner.set_state(flag, enable);
    }

    fn size_limits(&self, owner: Point) -> (Point, Point) {
        self.inner.size_limits(owner)
    }

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        let c = match ev {
            Event::KeyDown(k) if k.mods == Mods::NONE => match k.key {
                Key::Ins => Some(CM_DATA_ADD),
                Key::Enter => Some(CM_DATA_EDIT),
                Key::Del => Some(CM_DATA_DEL),
                _ => None,
            },
            _ => None,
        };
        // Двойной щелчок: окно видит обычный щелчок (выбор строки), а
        // правку ведёт студия — своё CM_RECORD_EDIT окно не посылает.
        if let Event::MouseDown(m) = ev {
            if m.double {
                m.double = false;
                self.inner.handle_event(ev, ctx);
                ctx.post_command(CM_DATA_EDIT, Info::None);
                ev.clear();
                return;
            }
        }
        if let Some(c) = c {
            ctx.post_command(c, Info::None);
            ev.clear();
            return;
        }
        self.inner.handle_event(ev, ctx);
    }
}

#[cfg(test)]
mod tests;
