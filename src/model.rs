//! Модель приложения, которое проектируется в TV Studio.
//!
//! * [`Form`] — диалоговое окно с элементами ([`Control`]);
//! * [`AppModel`] — «каркас» программы: строка меню, строка состояния,
//!   команды и действия, которые выполняются по командам;
//! * [`Project`] — каталог проекта Cargo + файл проекта `*.tvsp`
//!   + файлы форм `forms/*.tvf`.
//!
//! Модель не зависит от интерфейса: из неё строятся живые виджеты
//! (`builder`) и генерируется код на Rust (`codegen`).
//!
//! Подмодули (всё нужное снаружи доступно прямо из `model`):
//! `control` — элементы формы; `form` — форма; `app` — команды, меню,
//! строка состояния; `data` — таблицы данных; `project` — файл проекта;
//! `build_options` — параметры cargo; `cargo` — сведения из `Cargo.toml`.

pub use crate::keys::{key_expr, parse_key};
pub use crate::names::{camel, is_crate_name, is_ident, is_keyword, rust_str};

mod app;
mod build_options;
mod cargo;
mod control;
mod data;
mod form;
mod project;

pub use app::*;
pub use build_options::*;
pub use cargo::*;
pub use control::*;
pub use data::{control_fits, DataEditor, DataField, DataKind, DataTable};
pub use form::*;
pub use project::*;

#[cfg(test)]
mod tests;
