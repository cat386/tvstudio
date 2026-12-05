//! # TV Studio
//!
//! Среда визуальной разработки текстовых приложений на tvision-rs:
//! дизайнер форм, инспектор свойств, модель приложения (меню, строка
//! состояния, команды), генерация кода на Rust, редактор кода с
//! подсветкой и сборка через cargo.
//!
//! | Модуль | Что в нём |
//! |--------|-----------|
//! | [`model`] | модель: формы, элементы, меню, команды, проект |
//! | [`props`] | свойства элементов для инспектора |
//! | [`builder`] | живой диалог tvision-rs по модели формы |
//! | [`codegen`] | генерация кода на Rust |
//! | [`designer`] | дизайнер форм (окно и холст) |
//! | [`inspector`] | инспектор свойств |
//! | [`toolwins`] | палитра, дерево проекта, сообщения |
//! | [`appdesign`] | редакторы меню, строки состояния, команд |
//! | [`codeedit`], [`highlight`], [`hover`] | редактор кода, подсветка, всплывающие подсказки |
//! | [`lsp`], [`words`] | клиент LSP (rust-analyzer, crates-lsp), слова проекта для дополнения |
//! | [`runner`] | запуск cargo в фоне |
//! | [`debug`] | отладка lldb/gdb после сборки |
//! | [`dialogs`] | прочие диалоги и настройки среды |
//! | [`yaml`], [`toml`], [`json`] | формат файлов проекта и форм (YAML; старые — TOML и JSON); TOML — ещё и Cargo.toml |
//! | [`names`], [`keys`] | имена Rust и сочетания клавиш (общие для модели, импорта и генерации) |
//! | [`formextract`] | извлечение форм из диалогов в коде |
//! | [`importer`] | импорт готовой программы на tvision-rs |
//! | [`ide`] | среда: меню, [`ide::Ide`], glue-модули (проект, формы, git, сборка, LSP…) |

pub mod appdesign;
pub mod builder;
pub mod cmds;
pub mod codeedit;
pub mod codegen;
pub mod datadesign;
pub mod datarun;
pub mod debug;
pub mod designer;
pub mod dialogs;
mod fileio;
pub mod formextract;
pub mod git;
mod git_ui;
pub mod highlight;
pub mod hover;
pub mod ide;
pub mod importer;
pub mod inspector;
pub mod json;
mod keyboard_layout;
pub mod keys;
pub mod lsp;
pub mod model;
pub mod modfile;
pub mod names;
pub mod props;
pub mod runner;
pub mod rustfmt;
mod rustlex;
pub mod sqlconsole;
mod start_page;
pub mod testpick;
pub mod textsearch;
pub mod toml;
pub mod toolwins;
pub mod ui_commands;
pub mod words;
pub mod yaml;
