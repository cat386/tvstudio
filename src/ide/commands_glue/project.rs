//! Проект, модель приложения, дерево.

use super::imports::*;

impl Ide {
    pub(in crate::ide::commands_glue) fn command_project(&mut self, app: &mut Program, c: u16, info: &Info) -> bool {
        match c {
            crate::start_page::OPEN_RECENT => {
                if let Info::Str(path) = info {
                    self.open_project(app, Path::new(path));
                }
                true
            }
            CM_NEW_PROJECT => {
                self.new_project(app);
                true
            }
            CM_OPEN_PROJECT => {
                self.choose_project_file(app);
                true
            }
            CM_RECENT => {
                self.recent(app);
                true
            }
            CM_IMPORT => {
                self.import(app);
                true
            }
            CM_CLOSE_PROJECT => {
                if self.close_project(app) {
                    self.show_start(app);
                }
                true
            }
            CM_DEPENDENCIES => {
                self.dependencies(app);
                true
            }
            CM_TREE_NEW => {
                self.tree_new_file(app);
                true
            }
            CM_TREE_RENAME => {
                self.tree_rename_file(app);
                true
            }
            CM_TREE_DELETE => {
                self.tree_delete_file(app);
                true
            }
            CM_PROJ_OPEN => {
                let data = self.project_win.and_then(|id| app.find::<ProjectWindow>(id)).and_then(|w| w.current_data()).unwrap_or_default();
                self.open_tree_item(app, &data);
                true
            }
            CM_EDIT_MENU => {
                self.edit_model(app, LeKind::Menu);
                true
            }
            CM_EDIT_STATUS => {
                self.edit_model(app, LeKind::Status);
                true
            }
            CM_EDIT_COMMANDS => {
                self.edit_model(app, LeKind::Commands);
                true
            }
            CM_APP_OPTIONS => {
                self.app_options(app);
                true
            }
            CM_EDIT_DATA => {
                self.edit_data(app, None);
                true
            }
            CM_OPEN_RECORDS => {
                self.open_records(app, None);
                true
            }
            CM_SQL_CONSOLE => {
                self.open_sql_console(app, None);
                true
            }
            CM_SQL_RUN => {
                self.sql_run(app);
                true
            }
            CM_SQL_TABLE => {
                self.sql_table(app);
                true
            }
            CM_DATA_ADD | CM_DATA_EDIT | CM_DATA_DEL => {
                self.data_record(app, c);
                true
            }
            CM_EXTRACT_FORMS => {
                self.extract_forms(app);
                true
            }
            CM_GENERATE => {
                self.save_all(app);
                self.generate(app, false);
                true
            }
            _ => false,
        }
    }

    pub(in crate::ide::commands_glue) fn open_tree_item(&mut self, app: &mut Program, data: &str) {
        if let Some(t) = data.strip_prefix("records:") {
            self.open_records(app, Some(t));
        } else if let Some(t) = data.strip_prefix("table:") {
            self.edit_data(app, Some(t));
        } else if let Some(f) = data.strip_prefix("form:") {
            self.open_form(app, f);
        } else if let Some(f) = data.strip_prefix("file:") {
            self.open_file(app, Path::new(f), None);
        } else {
            match data {
                "model:menu" => self.edit_model(app, LeKind::Menu),
                "model:status" => self.edit_model(app, LeKind::Status),
                "model:commands" => self.edit_model(app, LeKind::Commands),
                "model:options" => self.app_options(app),
                "data" => self.edit_data(app, None),
                _ => {}
            }
        }
    }
}
