//! Доступность пунктов меню в зависимости от состояния.

use super::imports::*;

impl Ide {
    pub(in crate::ide) fn update_commands(&self, app: &mut Program) {
        let has_p = self.project.is_some();
        let running = self.job.is_some();
        let has_d = Self::top_designer(app).is_some();
        let set = |app: &mut Program, c: u16, on: bool| {
            if on {
                app.enable_command(c)
            } else {
                app.disable_command(c)
            }
        };
        let has_forms = self.project.as_ref().map(|p| p.has_forms()).unwrap_or(false);
        for c in [CM_CHECK, CM_BUILD, CM_RUN, CM_DEBUG, CM_TEST, CM_TEST_HERE, CM_TEST_AGAIN, CM_CLEAN, CM_BUILD_OPTS] {
            set(app, c, has_p && !running);
        }
        set(app, CM_GENERATE, has_forms && !running);
        set(app, CM_STOP, running);
        for c in [
            CM_EXTRACT_FORMS,
            CM_NEW_FORM,
            CM_OPEN_FORM,
            CM_EDIT_MENU,
            CM_EDIT_STATUS,
            CM_EDIT_COMMANDS,
            CM_APP_OPTIONS,
            CM_EDIT_DATA,
            CM_OPEN_RECORDS,
        ] {
            set(app, c, has_forms);
        }
        for c in [CM_CLOSE_PROJECT, CM_FIND_FILES, CM_REPLACE_FILES, CM_GOTO_FILE, CM_DEPENDENCIES] {
            set(app, c, has_p);
        }
        for c in [CM_SHOW_PALETTE, CM_SHOW_INSPECTOR] {
            set(app, c, has_forms);
        }
        for c in [CM_DS_PROPS, CM_FORM_TEST, CM_DS_DUP, CM_GRID, CM_TABNUM, CM_DS_FRONT, CM_DS_BACK, CM_DS_FORWARD, CM_DS_BACKWARD] {
            set(app, c, has_d);
        }
        set(app, CM_FORM_CODE, has_d && has_p);
        set(app, CM_REMOVE_FORM, has_d && has_p);
        for i in 0..Align::ALL.len() as u16 {
            set(app, CM_ALIGN_BASE + i, has_d);
        }
        for i in 0..Kind::ALL.len() as u16 {
            set(app, CM_INS_BASE + i, has_d);
        }
        let code = Self::current_window(app).map(|id| app.find::<CodeWindow>(id).is_some()).unwrap_or(false);
        set(app, CM_DS_DUP, has_d && !code);
        set(app, CM_GOTO, code);
        for c in [CM_COMPLETE, CM_GOTO_DEF, CM_FIND_REFS, CM_CODE_ACTIONS, CM_SYMBOL_FILE, CM_RENAME] {
            set(app, c, code && self.any_lsp());
        }
        set(app, CM_NAV_BACK, !self.lsp_state.nav.is_empty());
        set(app, CM_DIAGNOSTICS, self.any_lsp());
        set(app, CM_SYMBOL_PROJECT, self.lsp.is_some());
        let locs = self.messages.and_then(|id| app.find::<MessagesWindow>(id)).map(|m| m.entries.iter().any(|e| e.loc.is_some())).unwrap_or(false);
        set(app, CM_NEXT_ERR, locs);
        set(app, CM_PREV_ERR, locs);
    }
}
