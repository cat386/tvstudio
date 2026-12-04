//! SQL-консоль студии: запросы к базе SQLite (Проект → SQL-консоль).
//!
//! Окно [`SqlWindow`]: слева дерево «таблицы → столбцы», сверху строка
//! запроса (Enter или Ctrl+Enter — выполнить, ↑ / ↓ — история сеанса), под
//! ней строка состояния с числом строк или ошибкой SQLite, внизу результат
//! таблицей (не больше [`MAX_ROWS`] строк).
//!
//! Работа с базой — через слой `tvision-sql` (крейт рабочего пространства
//! tvision-rs): соединение `Database`, результат — модель `SqlQueryModel`
//! прямо в `Table`. Запросы, меняющие данные или структуру базы,
//! выполняются в транзакции: [`execute`] открывает её (`Transaction`) и
//! сообщает, сколько строк изменится, а среда спрашивает «Применить» или
//! «Отменить» и завершает её [`finish`].
//! Управлять транзакциями самому (`BEGIN`, `COMMIT`…) консоль не даёт.
//!
//! Разбор текста ([`split_statements`], [`classify`]) работает и без
//! SQLite; окно и выполнение — только с признаком `sqlite` (по умолчанию).

#[cfg(feature = "sqlite")]
use std::path::{Path, PathBuf};
#[cfg(feature = "sqlite")]
use std::rc::Rc;

#[cfg(feature = "sqlite")]
use tvision::*;
#[cfg(feature = "sqlite")]
use tvision_sql::{Database, ResultSet, SqlError, SqlQueryModel, Transaction};

#[cfg(feature = "sqlite")]
use crate::cmds::*;

/// Сколько строк результата показывать.
pub const MAX_ROWS: usize = 1000;

// ======================================================================
// Разбор текста запроса
// ======================================================================

/// Разбить текст на отдельные команды по `;` вне строк, имён в кавычках и
/// комментариев. Пустые команды (и одни комментарии) отбрасываются;
/// завершающая `;` не входит в команду.
pub fn split_statements(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' | '`' | '[' => {
                let close = if c == '[' { ']' } else { c };
                cur.push(c);
                for d in chars.by_ref() {
                    cur.push(d);
                    // Удвоенная кавычка внутри строки — та же строка: она
                    // закроется и сразу откроется снова.
                    if d == close {
                        break;
                    }
                }
            }
            '-' if chars.peek() == Some(&'-') => {
                for d in chars.by_ref() {
                    if d == '\n' {
                        cur.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = ' ';
                for d in chars.by_ref() {
                    if prev == '*' && d == '/' {
                        break;
                    }
                    prev = d;
                }
                cur.push(' ');
            }
            ';' => {
                let s = cur.trim();
                if !s.is_empty() {
                    out.push(s.to_string());
                }
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    let s = cur.trim();
    if !s.is_empty() {
        out.push(s.to_string());
    }
    out
}

/// Слова команды вне строк и имён в кавычках — заглавными.
fn words(stmt: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut w = String::new();
    let mut chars = stmt.chars();
    let flush = |w: &mut String, out: &mut Vec<String>| {
        if !w.is_empty() {
            out.push(w.to_uppercase());
            w.clear();
        }
    };
    while let Some(c) = chars.next() {
        if matches!(c, '\'' | '"' | '`' | '[') {
            flush(&mut w, &mut out);
            let close = if c == '[' { ']' } else { c };
            for d in chars.by_ref() {
                if d == close {
                    break;
                }
            }
        } else if c.is_alphanumeric() || c == '_' {
            w.push(c);
        } else {
            flush(&mut w, &mut out);
        }
    }
    flush(&mut w, &mut out);
    out
}

/// Что делает команда.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Только читает: `SELECT`, `VALUES`, `EXPLAIN`, `PRAGMA` без `=`.
    Read,
    /// Меняет строки: `INSERT`, `UPDATE`, `DELETE`, `REPLACE`.
    Change,
    /// Меняет структуру или настройки базы: `CREATE`, `DROP`, `ALTER`,
    /// `PRAGMA x = …` и всё незнакомое.
    Schema,
    /// В консоли не выполняется (причина).
    Forbidden(&'static str),
}

/// Вид команды по её словам.
pub fn classify(stmt: &str) -> Kind {
    let w = words(stmt);
    let Some(first) = w.first() else { return Kind::Read };
    let changes = |w: &[String]| w.iter().any(|x| matches!(x.as_str(), "INSERT" | "UPDATE" | "DELETE" | "REPLACE"));
    match first.as_str() {
        "SELECT" | "VALUES" | "EXPLAIN" => Kind::Read,
        "WITH" if changes(&w) => Kind::Change,
        "WITH" => Kind::Read,
        "PRAGMA" if stmt.contains('=') => Kind::Schema,
        "PRAGMA" => Kind::Read,
        "INSERT" | "UPDATE" | "DELETE" | "REPLACE" => Kind::Change,
        "BEGIN" | "COMMIT" | "END" | "ROLLBACK" | "SAVEPOINT" | "RELEASE" => {
            Kind::Forbidden("транзакциями управляет консоль: изменения применяются после подтверждения")
        }
        "VACUUM" | "ATTACH" | "DETACH" => Kind::Forbidden("эта команда не выполняется внутри транзакции консоли"),
        _ => Kind::Schema,
    }
}

// ======================================================================
// Выполнение (слой баз данных tvision-sql)
// ======================================================================

/// Итог [`execute`].
#[cfg(feature = "sqlite")]
pub enum Outcome<'db> {
    /// Результат чтения (`rows.truncated` — строк больше [`MAX_ROWS`]).
    Rows { rows: ResultSet },
    /// Изменения выполнены в открытой транзакции `tx` и ждут [`finish`]:
    /// `changed` — сколько строк изменится, `schema` — меняется структура.
    /// Удаление `tx` без [`finish`] — откат.
    Pending { tx: Transaction<'db>, changed: u64, schema: bool, statements: usize },
}

/// Ошибка слоя — текстом для строки состояния.
#[cfg(feature = "sqlite")]
fn text(e: SqlError) -> String {
    e.to_string()
}

/// Выполнить текст запроса. Чтение — одна команда; изменения — одна или
/// несколько, в транзакции, которую закрывает [`finish`].
#[cfg(feature = "sqlite")]
pub fn execute<'db>(db: &'db Database, text_sql: &str) -> Result<Outcome<'db>, String> {
    let stmts = split_statements(text_sql);
    if stmts.is_empty() {
        return Err("Введите запрос.".into());
    }
    let kinds: Vec<Kind> = stmts.iter().map(|s| classify(s)).collect();
    for (s, k) in stmts.iter().zip(&kinds) {
        if let Kind::Forbidden(why) = k {
            let word = words(s).into_iter().next().unwrap_or_default();
            return Err(format!("{word}: {why}."));
        }
    }
    let reads = kinds.iter().filter(|k| **k == Kind::Read).count();
    if reads == stmts.len() {
        if stmts.len() > 1 {
            return Err("Запросы на чтение выполняются по одному.".into());
        }
        return read(db, &stmts[0]).map(|rows| Outcome::Rows { rows });
    }
    if reads > 0 {
        return Err("Не смешивайте чтение и изменения: выполните их по отдельности.".into());
    }
    let tx = db.transaction().map_err(text)?;
    let mut changed = 0;
    let mut schema = false;
    for (s, k) in stmts.iter().zip(&kinds) {
        match db.query(s).exec() {
            Ok(n) if *k == Kind::Change => changed += n,
            Ok(_) => schema = true,
            // `tx` удаляется — откат всех команд.
            Err(e) => return Err(if stmts.len() > 1 { format!("{e} (в команде «{}»)", short(s)) } else { e.to_string() }),
        }
    }
    Ok(Outcome::Pending { tx, changed, schema, statements: stmts.len() })
}

/// Завершить транзакцию [`Outcome::Pending`]: применить или отменить.
#[cfg(feature = "sqlite")]
pub fn finish(tx: Transaction<'_>, apply: bool) -> Result<(), String> {
    if apply { tx.commit() } else { tx.rollback() }.map_err(text)
}

/// Чтение с пределом [`MAX_ROWS`]: `SELECT` / `VALUES` / `WITH`
/// оборачиваются в `SELECT * FROM (…) LIMIT`, чтобы не читать лишнего.
#[cfg(feature = "sqlite")]
fn read(db: &Database, stmt: &str) -> Result<ResultSet, String> {
    let first = words(stmt).into_iter().next().unwrap_or_default();
    let limited = matches!(first.as_str(), "SELECT" | "VALUES" | "WITH")
        .then(|| db.query(&format!("SELECT * FROM ({stmt}) LIMIT {}", MAX_ROWS + 1)).limit(MAX_ROWS).fetch_all().ok())
        .flatten();
    match limited {
        Some(r) => Ok(r),
        // Обёртка не подошла (или это PRAGMA / EXPLAIN) — как есть; заодно
        // так ошибка SQLite говорит о самом запросе, а не об обёртке.
        None => db.query(stmt).limit(MAX_ROWS).fetch_all().map_err(text),
    }
}

/// Начало команды для сообщения.
#[cfg(feature = "sqlite")]
fn short(s: &str) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 40 {
        format!("{}…", one.chars().take(40).collect::<String>())
    } else {
        one
    }
}

/// Таблица или представление базы со столбцами.
#[cfg(feature = "sqlite")]
#[derive(Clone, Debug, PartialEq)]
pub struct DbTable {
    pub name: String,
    /// `table` или `view`.
    pub kind: String,
    /// «имя ТИП» каждого столбца.
    pub columns: Vec<String>,
}

/// Таблицы и представления базы (без служебных `sqlite_*`) по имени.
#[cfg(feature = "sqlite")]
pub fn schema(db: &Database) -> Result<Vec<DbTable>, String> {
    let rows = db
        .query("SELECT name, type FROM sqlite_master WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .fetch_all()
        .map_err(text)?;
    let mut out = Vec::new();
    for r in &rows.rows {
        let name = r.value("name").to_text();
        let columns = db
            .columns(&name)
            .map_err(text)?
            .into_iter()
            .map(|c| if c.decl_type.is_empty() { c.name } else { format!("{} {}", c.name, c.decl_type) })
            .collect();
        out.push(DbTable { name, kind: r.value("type").to_text(), columns });
    }
    Ok(out)
}

// ======================================================================
// Окно
// ======================================================================

/// Окно SQL-консоли одной базы. Выполнение ведёт среда по команде
/// [`CM_SQL_RUN`] (ей нужен модальный вопрос «Применить?»), выбор таблицы
/// в дереве — [`CM_SQL_TABLE`].
#[cfg(feature = "sqlite")]
pub struct SqlWindow {
    pub win: Window,
    /// Файл базы.
    pub path: PathBuf,
    /// Соединение (`Rc`: транзакция держит его, пока открыт вопрос «Применить?»).
    pub db: Rc<Database>,
    /// Результат последнего чтения — модель таблицы.
    pub model: SqlQueryModel,
    pub tree: ViewId,
    pub query: ViewId,
    pub status: ViewId,
    pub table: ViewId,
    /// Запросы сеанса (последний — в конце) и позиция при листании ↑ / ↓.
    history: Vec<String>,
    hist_pos: usize,
}

#[cfg(feature = "sqlite")]
impl SqlWindow {
    /// Открыть базу `path` (файл создаётся, если его нет).
    pub fn open(bounds: Rect, path: &Path) -> Result<Self, String> {
        let db = Database::open(&format!("sqlite:{}", path.display())).map_err(|e| format!("{}: {}", path.display(), e.message))?;
        let model = SqlQueryModel::new();
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let mut win = Window::new(bounds, &format!("SQL — {name}"), 0);
        let (w, h) = (bounds.width(), bounds.height());
        let tw = (w / 4).clamp(16, 30);
        let mut tsb = ScrollBar::new(Rect::new(tw + 1, 1, tw + 2, h - 1));
        tsb.vs.grow_mode = gf::GROW_HI_Y;
        let tsb = win.add(tsb);
        let mut tv = TreeView::new(Rect::new(1, 1, tw + 1, h - 1), Vec::new(), Some(tsb), None).lines(true);
        tv.vs.grow_mode = gf::GROW_HI_Y;
        let tree = win.add(tv);
        let x = tw + 3;
        let mut input = InputLine::new(Rect::new(x, 2, w - 2, 3), 4000);
        input.vs.grow_mode = gf::GROW_HI_X;
        let query = win.add(input);
        let mut label = Label::new(Rect::new(x, 1, w - 2, 2), "~З~апрос: Enter — выполнить, ↑↓ — история", Some(query));
        label.vs.grow_mode = gf::GROW_HI_X;
        win.add(label);
        let mut st = StaticText::new(Rect::new(x, 3, w - 2, 5), "");
        st.vs.grow_mode = gf::GROW_HI_X;
        let status = win.add(st);
        let vsb = win.add(ScrollBar::new(Rect::new(w - 2, 5, w - 1, h - 2)));
        let hsb = win.add(ScrollBar::new(Rect::new(x, h - 2, w - 2, h - 1)));
        let mut t = Table::new(Rect::new(x, 5, w - 2, h - 2), Box::new(model.clone()), Some(vsb), Some(hsb)).grid(true);
        t.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
        let table = win.add(t);
        win.add(crate::toolwins::Relay::new(tree, CM_SQL_TABLE));
        win.group.vs.help_ctx = HC_SQL;
        for id in [tree, query, table] {
            if let Some(v) = win.group.view_mut(id) {
                v.vs_mut().help_ctx = HC_SQL;
            }
        }
        win.select(query);
        let mut sw =
            SqlWindow { win, path: path.to_path_buf(), db: Rc::new(db), model, tree, query, status, table, history: Vec::new(), hist_pos: 0 };
        sw.refresh_tree();
        sw.set_status("Введите запрос SQL и нажмите Enter. Выбор таблицы в дереве — её строки.");
        Ok(sw)
    }

    /// Текст строки запроса.
    pub fn query_text(&self) -> String {
        self.win.group.find::<InputLine>(self.query).map(|l| l.text()).unwrap_or_default()
    }

    pub fn set_query(&mut self, s: &str) {
        let id = self.query;
        if let Some(l) = self.win.group.find_mut::<InputLine>(id) {
            l.set_text(s);
        }
    }

    /// Запомнить выполненный запрос (повтор подряд — один раз).
    pub fn remember(&mut self, q: &str) {
        let q = q.trim();
        if !q.is_empty() && self.history.last().map(String::as_str) != Some(q) {
            self.history.push(q.to_string());
        }
        self.hist_pos = self.history.len();
    }

    /// ↑ (`back`) / ↓ по истории; после последнего — пустая строка.
    pub fn history_step(&mut self, back: bool) {
        if self.history.is_empty() {
            return;
        }
        self.hist_pos = if back { self.hist_pos.saturating_sub(1) } else { (self.hist_pos + 1).min(self.history.len()) };
        let s = self.history.get(self.hist_pos).cloned().unwrap_or_default();
        self.set_query(&s);
    }

    /// Строка состояния под запросом: число строк, итог или ошибка.
    pub fn set_status(&mut self, s: &str) {
        let id = self.status;
        if let Some(t) = self.win.group.find_mut::<StaticText>(id) {
            t.text = s.to_string();
        }
    }

    pub fn status_text(&self) -> String {
        self.win.group.find::<StaticText>(self.status).map(|t| t.text.clone()).unwrap_or_default()
    }

    /// Показать результат чтения (`NULL` — «·», не пустая строка).
    pub fn show_rows(&mut self, rows: ResultSet) {
        let (n, truncated) = (rows.len(), rows.truncated);
        self.model.set_result(rows);
        self.reset_table();
        let s = match (n, truncated) {
            (_, true) => format!("Показаны первые {MAX_ROWS} строк: результат длиннее."),
            (0, _) => "Строк нет.".to_string(),
            (n, _) => format!("Строк: {n}."),
        };
        self.set_status(&s);
    }

    /// Очистить таблицу результата.
    pub fn clear_rows(&mut self) {
        self.model.clear();
        self.reset_table();
    }

    /// Новые столбцы результата: столбцы таблицы заново, ширина по данным.
    fn reset_table(&mut self) {
        let id = self.table;
        if let Some(t) = self.win.group.find_mut::<Table>(id) {
            t.set_model(Box::new(self.model.clone()));
            t.auto_width(200);
        }
    }

    /// Ячейки результата (для проверок и копирования): заголовки и строки.
    pub fn result(&self) -> (Vec<String>, Vec<Vec<String>>) {
        let Some(t) = self.win.group.find::<Table>(self.table) else { return Default::default() };
        let m = t.model();
        let heads = (0..m.col_count()).map(|c| m.header(c)).collect();
        let rows = (0..m.row_count()).map(|r| (0..m.col_count()).map(|c| m.cell(r, c)).collect()).collect();
        (heads, rows)
    }

    /// Перечитать дерево таблиц (после изменения структуры).
    pub fn refresh_tree(&mut self) {
        let roots = match schema(&self.db) {
            Ok(ts) if ts.is_empty() => vec![TreeNode::new("(таблиц нет)")],
            Ok(ts) => ts
                .into_iter()
                .map(|t| {
                    let icon = if t.kind == "view" { '◇' } else { '▤' };
                    let cols = t.columns.iter().map(|c| TreeNode::new(c).icon('·')).collect();
                    TreeNode::new(&t.name).icon(icon).data(&format!("table:{}", t.name)).children(cols)
                })
                .collect(),
            Err(e) => vec![TreeNode::new(&format!("ошибка: {e}"))],
        };
        let id = self.tree;
        if let Some(t) = self.win.group.find_mut::<TreeView>(id) {
            t.set_roots(roots);
        }
    }

    /// Таблица под курсором дерева (узел таблицы или её столбца).
    pub fn tree_table(&self) -> Option<String> {
        let t = self.win.group.find::<TreeView>(self.tree)?;
        let path = t.cursor_path()?;
        let node = t.node(&path[..1])?;
        node.data.strip_prefix("table:").map(str::to_string)
    }

    fn query_focused(&self) -> bool {
        self.win.group.current_view().map(|v| v.vs().id) == Some(self.query)
    }
}

#[cfg(feature = "sqlite")]
impl View for SqlWindow {
    tvision::impl_group_basics!(win.group);

    fn as_window(&self) -> Option<&Window> {
        Some(&self.win)
    }

    fn as_window_mut(&mut self) -> Option<&mut Window> {
        Some(&mut self.win)
    }

    fn draw(&self, dc: &mut DrawCtx) {
        self.win.draw(dc);
    }

    fn palette(&self) -> &'static [u8] {
        self.win.palette()
    }

    fn set_state(&mut self, flag: u16, enable: bool) {
        self.win.set_state(flag, enable);
    }

    fn size_limits(&self, owner: Point) -> (Point, Point) {
        let (_, max) = self.win.size_limits(owner);
        (Point::new(60, 12), max)
    }

    fn handle_event(&mut self, ev: &mut Event, ctx: &mut Ctx) {
        if let Event::KeyDown(k) = ev {
            if self.query_focused() {
                match (k.key, k.mods) {
                    (Key::Enter, Mods::NONE | Mods::CTRL) => {
                        ctx.post_command(CM_SQL_RUN, Info::None);
                        ev.clear();
                        return;
                    }
                    (Key::Up | Key::Down, Mods::NONE) => {
                        self.history_step(k.key == Key::Up);
                        ev.clear();
                        return;
                    }
                    _ => {}
                }
            }
        }
        self.win.handle_event(ev, ctx);
    }
}

#[cfg(test)]
mod tests;
