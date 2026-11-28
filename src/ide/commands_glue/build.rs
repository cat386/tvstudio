//! Сборка и cargo.

use super::imports::*;

impl Ide {
    pub(in crate::ide::commands_glue) fn command_build(&mut self, app: &mut Program, c: u16) -> bool {
        match c {
            CM_CHECK => {
                self.cargo(app, &["check", "--message-format=short"], "Проверка", After::Nothing);
                true
            }
            CM_BUILD => {
                self.cargo(app, &["build", "--message-format=short"], "Сборка", After::Nothing);
                true
            }
            CM_RUN => {
                self.cargo(app, &["build", "--message-format=short"], "Сборка", After::Run);
                true
            }
            CM_DEBUG => {
                self.debug_build(app);
                true
            }
            CM_TEST => {
                self.cargo(app, &["test", "--message-format=short"], "Тесты", After::Nothing);
                true
            }
            CM_CLEAN => {
                self.cargo(app, &["clean"], "Очистка", After::Nothing);
                true
            }
            CM_BUILD_OPTS => {
                self.build_options(app);
                true
            }
            CM_STOP => {
                if let Some(j) = &self.job {
                    j.kill();
                    self.say(app, "— Остановлено.");
                }
                true
            }
            _ => false,
        }
    }
}