//! Клиент Language Server Protocol (rust-analyzer для `.rs`, crates-lsp для `Cargo.toml`).
//!
//! Сервер — отдельный процесс; обмен — JSON-RPC 2.0 через stdin/stdout,
//! каждое сообщение предваряется заголовком `Content-Length: N\r\n\r\n`.
//! Чтение идёт в фоновом потоке, разобранные сообщения приходят в
//! основной поток через канал: среда забирает их в простое
//! ([`LspClient::poll`]) — интерфейс не ждёт сервер никогда.
//!
//! Что поддержано: синхронизация документов (`didOpen` / `didChange`
//! целиком / `didSave` / `didClose`), диагностика (`publishDiagnostics`),
//! дополнение (`textDocument/completion`), переход к определению
//! (`textDocument/definition`), поиск ссылок (`textDocument/references`),
//! ход индексации (`$/progress`).
//!
//! Позиции: LSP считает столбцы в единицах UTF-16, редактор — в символах.
//! Клиент предлагает серверу UTF-32 (= символы; rust-analyzer умеет) и
//! пересчитывает, если сервер выбрал UTF-16.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, sync_channel, Receiver, SyncSender, TrySendError};
use std::time::{Duration, Instant};

use crate::json::{self, Json};

// ======================================================================
// URI и позиции
// ======================================================================

/// Путь → `file:///…` (с процентным кодированием, как в VS Code).
pub fn path_to_uri(p: &Path) -> String {
    let s = p.display().to_string().replace('\\', "/");
    let s = if s.starts_with('/') { s } else { format!("/{}", s) };
    let mut out = String::from("file://");
    for b in s.bytes() {
        let c = b as char;
        if c.is_ascii_alphanumeric() || "/-._~".contains(c) {
            out.push(c);
        } else if c == ':' {
            out.push_str("%3A");
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// `file:///…` → путь.
pub fn uri_to_path(uri: &str) -> PathBuf {
    let rest = uri.strip_prefix("file://").unwrap_or(uri);
    let bytes = rest.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&rest[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    let s = String::from_utf8_lossy(&out).to_string();
    // Windows: «/C:/…» → «C:/…».
    let b = s.as_bytes();
    if b.len() > 2 && b[0] == b'/' && b[2] == b':' && b[1].is_ascii_alphabetic() {
        return PathBuf::from(&s[1..]);
    }
    PathBuf::from(s)
}

/// Кодировка столбцов, о которой договорились с сервером.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf16,
    Utf32,
    Utf8,
}

/// Столбец в символах → столбец в единицах сервера.
pub fn col_to_lsp(line: &str, col: usize, enc: Encoding) -> usize {
    let pre = line.chars().take(col);
    match enc {
        Encoding::Utf32 => col,
        Encoding::Utf16 => pre.map(|c| c.len_utf16()).sum(),
        Encoding::Utf8 => pre.map(|c| c.len_utf8()).sum(),
    }
}

/// Столбец сервера → столбец в символах.
pub fn col_from_lsp(line: &str, col: usize, enc: Encoding) -> usize {
    if enc == Encoding::Utf32 {
        return col;
    }
    let mut units = 0;
    for (i, c) in line.chars().enumerate() {
        if units >= col {
            return i;
        }
        units += if enc == Encoding::Utf16 { c.len_utf16() } else { c.len_utf8() };
    }
    line.chars().count()
}

// ======================================================================
// Данные
// ======================================================================

/// Важность диагностики.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error = 1,
    Warning = 2,
    Info = 3,
    Hint = 4,
}

/// Позиция в документе (строка и столбец в единицах сервера, с 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct LPos {
    pub line: usize,
    pub col: usize,
}

/// Диапазон.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct LRange {
    pub start: LPos,
    pub end: LPos,
}

/// Диагностика.
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub range: LRange,
    pub severity: Severity,
    pub message: String,
    /// Код (E0308) и источник (rustc, rust-analyzer).
    pub code: String,
    pub source: String,
}

/// Место в файле.
#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub path: PathBuf,
    pub range: LRange,
}

/// Вариант дополнения.
#[derive(Clone, Debug, PartialEq)]
pub struct CompletionItem {
    pub label: String,
    /// Подробности (тип, сигнатура).
    pub detail: String,
    /// Вид: fn, struct, field… (для значка).
    pub kind: i64,
    /// Текст вставки (сниппеты уже развёрнуты в обычный текст).
    pub insert: String,
    /// Что заменить (если сервер указал `textEdit`).
    pub range: Option<LRange>,
    /// По чему фильтровать.
    pub filter: String,
    pub sort: String,
    /// Дополнительные правки при выборе (`additionalTextEdits`): например,
    /// `use` для элемента из другого крейта или модуля.
    pub edits: Vec<TextEdit>,
    /// Исходный вариант — для догрузки правок (`completionItem/resolve`),
    /// если сервер прислал их не сразу (есть `data`).
    pub resolve: Option<Json>,
}

/// Подсказка в тексте (inlay hint): позиция и надпись.
#[derive(Clone, Debug, PartialEq)]
pub struct InlayHint {
    pub pos: LPos,
    pub label: String,
}

/// Замена текста: диапазон и новый текст.
#[derive(Clone, Debug, PartialEq)]
pub struct TextEdit {
    pub range: LRange,
    pub text: String,
}

/// Быстрое исправление (code action) с готовыми правками по файлам.
#[derive(Clone, Debug, PartialEq)]
pub struct CodeAction {
    pub title: String,
    /// Вид: `quickfix`, `refactor.rewrite`…
    pub kind: String,
    /// Предпочтительное исправление (`isPreferred`).
    pub preferred: bool,
    pub edits: Vec<(PathBuf, Vec<TextEdit>)>,
}

/// Символ файла или проекта (`documentSymbol`, `workspace/symbol`).
#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    pub name: String,
    /// Вид по-растовски: `fn`, `struct`, `mod`… (пусто — неизвестный).
    pub kind: &'static str,
    /// Где объявлен: `Parser`, `parser::tests` (пусто — верхний уровень).
    pub container: String,
    pub location: Location,
}

/// Вид символа LSP (`SymbolKind`) — словом Rust.
pub fn symbol_kind(k: i64) -> &'static str {
    match k {
        2..=4 => "mod",
        5 | 23 => "struct",
        6 | 12 => "fn",
        7 | 8 => "field",
        10 => "enum",
        11 => "trait",
        13 => "let",
        14 => "const",
        19 => "impl",
        22 => "variant",
        26 => "type",
        _ => "",
    }
}

/// Событие от сервера для среды.
#[derive(Clone, Debug, PartialEq)]
pub enum LspEvent {
    Hover {
        id: i64,
        text: String,
        markdown: bool,
    },
    /// Сервер готов (ответ на initialize).
    Ready {
        name: String,
    },
    Diagnostics {
        path: PathBuf,
        items: Vec<Diagnostic>,
    },
    Completion {
        id: i64,
        items: Vec<CompletionItem>,
        /// Список неполный (`isIncomplete`): при наборе запрашивать заново.
        incomplete: bool,
    },
    /// Догруженные правки выбранного варианта дополнения.
    CompletionResolved {
        id: i64,
        edits: Vec<TextEdit>,
    },
    Locations {
        id: i64,
        items: Vec<Location>,
    },
    InlayHints {
        id: i64,
        items: Vec<InlayHint>,
    },
    /// Быстрые исправления; действия без правок (только команды) отброшены.
    CodeActions {
        id: i64,
        items: Vec<CodeAction>,
    },
    /// Символы файла или проекта.
    Symbols {
        id: i64,
        items: Vec<Symbol>,
    },
    /// Правки переименования по файлам (пусто — переименовывать нечего).
    Rename {
        id: i64,
        edits: Vec<(PathBuf, Vec<TextEdit>)>,
    },
    /// Подсказка сигнатуры: подпись с выделенным «‹параметром›» (пусто — нет).
    Signature {
        id: i64,
        text: String,
    },
    /// Сервер просит заново запросить подсказки в тексте
    /// (`workspace/inlayHint/refresh`).
    RefreshHints,
    /// Ход длительной работы: заголовок, процент; `None` — закончено.
    Progress {
        title: String,
        percent: Option<i64>,
        done: bool,
    },
    /// Ошибка запроса.
    Error {
        id: i64,
        message: String,
    },
    /// Сообщение для пользователя (`window/showMessage`, `logMessage` ошибки).
    Message(String),
    /// Процесс сервера завершился.
    Exited,
}

// ======================================================================
// Разбор ответов
// ======================================================================

fn parse_pos(j: &Json) -> LPos {
    LPos { line: j.int("line", 0).max(0) as usize, col: j.int("character", 0).max(0) as usize }
}

fn parse_range(j: &Json) -> LRange {
    LRange { start: parse_pos(j.get("start").unwrap_or(&Json::Null)), end: parse_pos(j.get("end").unwrap_or(&Json::Null)) }
}

fn pos_json(p: LPos) -> Json {
    Json::obj(vec![("line", Json::i(p.line as i64)), ("character", Json::i(p.col as i64))])
}

fn range_json(r: LRange) -> Json {
    Json::obj(vec![("start", pos_json(r.start)), ("end", pos_json(r.end))])
}

/// Развернуть сниппет LSP в обычный текст: `foo(${1:x}, $2)$0` → `foo(x, )`.
pub fn strip_snippet(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '\\' if i + 1 < c.len() => {
                out.push(c[i + 1]);
                i += 2;
            }
            '$' if i + 1 < c.len() && c[i + 1].is_ascii_digit() => {
                i += 1;
                while i < c.len() && c[i].is_ascii_digit() {
                    i += 1;
                }
            }
            '$' if i + 1 < c.len() && c[i + 1] == '{' => {
                // ${N:текст} или ${N|a,b|}
                let mut j = i + 2;
                while j < c.len() && c[j].is_ascii_digit() {
                    j += 1;
                }
                let mut depth = 1;
                let start = j;
                let mut k = j;
                while k < c.len() && depth > 0 {
                    if c[k] == '{' {
                        depth += 1;
                    } else if c[k] == '}' {
                        depth -= 1;
                    }
                    k += 1;
                }
                let inner: String = c[start..k.saturating_sub(1).max(start)].iter().collect();
                if let Some(t) = inner.strip_prefix(':') {
                    out.push_str(&strip_snippet(t));
                } else if let Some(t) = inner.strip_prefix('|') {
                    out.push_str(t.trim_end_matches('|').split(',').next().unwrap_or(""));
                }
                i = k;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}

fn parse_completion(result: &Json) -> Vec<CompletionItem> {
    let items: &[Json] = match result {
        Json::Arr(a) => a,
        Json::Obj(_) => result.arr("items"),
        _ => &[],
    };
    let mut v: Vec<CompletionItem> = items
        .iter()
        .map(|it| {
            let label = it.str("label");
            let snippet = it.int("insertTextFormat", 1) == 2;
            let (raw, range) = match it.get("textEdit") {
                Some(te) => {
                    // TextEdit {range, newText} или InsertReplaceEdit {insert, replace, newText}.
                    let r = te.get("range").or_else(|| te.get("replace")).or_else(|| te.get("insert")).map(parse_range);
                    (te.str("newText"), r)
                }
                None => (Some(it.str("insertText")).filter(|s| !s.is_empty()).unwrap_or_else(|| label.clone()), None),
            };
            let insert = if snippet { strip_snippet(&raw) } else { raw };
            let detail = Some(it.str("detail"))
                .filter(|s| !s.is_empty())
                .or_else(|| it.get("labelDetails").map(|d| format!("{}{}", d.str("detail"), d.str("description"))))
                .unwrap_or_default();
            CompletionItem {
                edits: parse_text_edits(it.arr("additionalTextEdits")),
                resolve: it.get("data").map(|_| it.clone()),
                filter: Some(it.str("filterText")).filter(|s| !s.is_empty()).unwrap_or_else(|| label.clone()),
                sort: Some(it.str("sortText")).filter(|s| !s.is_empty()).unwrap_or_else(|| label.clone()),
                label,
                detail,
                kind: it.int("kind", 0),
                insert,
                range,
            }
        })
        .collect();
    v.sort_by(|a, b| a.sort.cmp(&b.sort));
    v
}

fn parse_locations(result: &Json) -> Vec<Location> {
    let one = |j: &Json| -> Option<Location> {
        // Location {uri, range} или LocationLink {targetUri, targetSelectionRange}.
        let uri = Some(j.str("uri")).filter(|s| !s.is_empty()).or_else(|| Some(j.str("targetUri")).filter(|s| !s.is_empty()))?;
        let range = j.get("range").or_else(|| j.get("targetSelectionRange")).or_else(|| j.get("targetRange")).map(parse_range).unwrap_or_default();
        Some(Location { path: uri_to_path(&uri), range })
    };
    match result {
        Json::Arr(a) => a.iter().filter_map(one).collect(),
        Json::Obj(_) => one(result).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Подсказки в тексте: надпись — строка или части `{value}`.
fn parse_inlay_hints(result: &Json) -> Vec<InlayHint> {
    let Json::Arr(a) = result else { return Vec::new() };
    a.iter()
        .map(|h| {
            let label = match h.get("label") {
                Some(Json::Str(s)) => s.clone(),
                Some(Json::Arr(parts)) => parts.iter().map(|p| p.str("value")).collect(),
                _ => String::new(),
            };
            InlayHint { pos: parse_pos(h.get("position").unwrap_or(&Json::Null)), label: label.trim().to_string() }
        })
        .filter(|h| !h.label.is_empty())
        .collect()
}

/// Список `TextEdit`.
fn parse_text_edits(list: &[Json]) -> Vec<TextEdit> {
    list.iter().map(|t| TextEdit { range: parse_range(t.get("range").unwrap_or(&Json::Null)), text: t.str("newText") }).collect()
}

/// Правки `WorkspaceEdit`: `changes` {uri: [TextEdit]} или `documentChanges`
/// (TextDocumentEdit; создание, переименование и удаление файлов пропускаются).
pub fn parse_workspace_edit(e: &Json) -> Vec<(PathBuf, Vec<TextEdit>)> {
    let edits = |list: &[Json]| -> Vec<TextEdit> {
        list.iter().map(|t| TextEdit { range: parse_range(t.get("range").unwrap_or(&Json::Null)), text: t.str("newText") }).collect()
    };
    let mut out: Vec<(PathBuf, Vec<TextEdit>)> = Vec::new();
    if let Some(Json::Obj(ch)) = e.get("changes") {
        for (uri, list) in ch {
            if let Json::Arr(l) = list {
                out.push((uri_to_path(uri), edits(l)));
            }
        }
    }
    for dc in e.arr("documentChanges") {
        if let Some(td) = dc.get("textDocument") {
            out.push((uri_to_path(&td.str("uri")), edits(dc.arr("edits"))));
        }
    }
    out.retain(|(_, e)| !e.is_empty());
    out
}

/// Символы: иерархия `DocumentSymbol` (вложенные — с путём родителей в
/// `container`) или плоский `SymbolInformation` (с `location`). Для иерархии
/// путь файла берётся из запроса — в ответе его нет.
fn parse_symbols(result: &Json, file: Option<&Path>) -> Vec<Symbol> {
    fn walk(list: &[Json], file: &Path, container: &str, out: &mut Vec<Symbol>) {
        for s in list {
            let name = s.str("name");
            let kind = symbol_kind(s.int("kind", 0));
            let range = s.get("selectionRange").or_else(|| s.get("range")).map(parse_range).unwrap_or_default();
            out.push(Symbol { name: name.clone(), kind, container: container.to_string(), location: Location { path: file.to_path_buf(), range } });
            let inner = if container.is_empty() { name } else { format!("{container}::{name}") };
            walk(s.arr("children"), file, &inner, out);
        }
    }
    let Json::Arr(a) = result else { return Vec::new() };
    let mut out = Vec::new();
    for s in a {
        if let Some(loc) = s.get("location") {
            let path = uri_to_path(&loc.str("uri"));
            let range = loc.get("range").map(parse_range).unwrap_or_default();
            out.push(Symbol {
                name: s.str("name"),
                kind: symbol_kind(s.int("kind", 0)),
                container: s.str("containerName"),
                location: Location { path, range },
            });
        } else if let Some(f) = file {
            walk(std::slice::from_ref(s), f, "", &mut out);
        }
    }
    out
}

/// Подпись активной сигнатуры; активный параметр — в «‹›». Параметр задан
/// строкой (ищется в подписи) или парой смещений `[начало, конец]` (UTF-16).
fn parse_signature(result: &Json) -> String {
    let sigs = result.arr("signatures");
    let Some(sig) = sigs.get(result.int("activeSignature", 0).max(0) as usize).or(sigs.first()) else { return String::new() };
    let label = sig.str("label");
    let active = sig.get("activeParameter").and_then(|p| p.as_i64()).or_else(|| result.get("activeParameter").and_then(|p| p.as_i64()));
    let Some(param) = active.and_then(|i| sig.arr("parameters").get(i.max(0) as usize)) else { return label };
    let to_byte = |u: i64| {
        let mut units = 0i64;
        for (b, c) in label.char_indices() {
            if units >= u {
                return b;
            }
            units += c.len_utf16() as i64;
        }
        label.len()
    };
    let span = match param.get("label") {
        Some(Json::Str(s)) => label.find(s.as_str()).map(|a| (a, a + s.len())),
        Some(Json::Arr(ab)) if ab.len() == 2 => Some((to_byte(ab[0].as_i64().unwrap_or(0)), to_byte(ab[1].as_i64().unwrap_or(0)))),
        _ => None,
    };
    match span {
        Some((a, b)) if a < b && b <= label.len() => format!("{}‹{}›{}", &label[..a], &label[a..b], &label[b..]),
        _ => label,
    }
}

/// Быстрые исправления: `CodeAction` с `edit`; голые `Command` и действия
/// только с командой отбрасываются (выполнять команды сервера среда не умеет).
fn parse_code_actions(result: &Json) -> Vec<CodeAction> {
    let Json::Arr(a) = result else { return Vec::new() };
    let mut v: Vec<CodeAction> = a
        .iter()
        .filter_map(|c| {
            let edits = parse_workspace_edit(c.get("edit")?);
            (!edits.is_empty()).then(|| CodeAction { title: c.str("title"), kind: c.str("kind"), preferred: c.bool("isPreferred", false), edits })
        })
        .collect();
    // Предпочтительные — первыми, затем исправления, затем остальное.
    v.sort_by_key(|c| (!c.preferred, !c.kind.starts_with("quickfix")));
    v
}

fn parse_diagnostics(params: &Json) -> (PathBuf, Vec<Diagnostic>) {
    let path = uri_to_path(&params.str("uri"));
    let items = params
        .arr("diagnostics")
        .iter()
        .map(|d| Diagnostic {
            range: parse_range(d.get("range").unwrap_or(&Json::Null)),
            severity: match d.int("severity", 1) {
                1 => Severity::Error,
                2 => Severity::Warning,
                3 => Severity::Info,
                _ => Severity::Hint,
            },
            message: d.str("message"),
            code: match d.get("code") {
                Some(Json::Str(s)) => s.clone(),
                Some(Json::Num(n)) => format!("{}", *n as i64),
                _ => String::new(),
            },
            source: d.str("source"),
        })
        .collect();
    (path, items)
}

// ======================================================================
// Клиент
// ======================================================================

/// Что было запрошено (чтобы понять ответ).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReqKind {
    Hover,
    Initialize,
    Completion,
    CompletionResolve,
    Definition,
    References,
    InlayHint,
    CodeAction,
    DocumentSymbol,
    WorkspaceSymbol,
    Rename,
    SignatureHelp,
    Shutdown,
    Other,
}

/// Клиент LSP: процесс сервера и состояние обмена.
pub struct LspClient {
    child: Child,
    writer: SyncSender<String>,
    write_errors: Receiver<String>,
    transport_error: Option<String>,
    transport_failed: bool,
    rx: Receiver<Option<Json>>,
    next_id: i64,
    pending: HashMap<i64, ReqKind>,
    /// Файл запроса символов документа: в ответе-иерархии пути нет.
    symbol_files: HashMap<i64, PathBuf>,
    /// Открытые документы: версия.
    docs: HashMap<PathBuf, i64>,
    pub encoding: Encoding,
    pub ready: bool,
    pub root: PathBuf,
    /// Язык документов (`languageId` в `didOpen`): `rust`, `toml`.
    pub language: String,
    /// Сообщения, отправленные до ответа на initialize (сервер их ждёт после).
    queued: Vec<Json>,
    /// Заголовки работ `$/progress` по токенам.
    progress: HashMap<String, String>,
    /// Последние строки stderr сервера (для сообщения об ошибке).
    pub stderr_tail: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// Сервер умеет подсказки в тексте (`inlayHintProvider`).
    pub has_inlay_hints: bool,
    /// Сервер умеет быстрые исправления (`codeActionProvider`).
    pub has_code_actions: bool,
    pub has_hover: bool,
}

// Один поток владеет stdin: порядок сообщений сохраняется, интерфейс
// не ждёт заполненную трубу. Очередь ограничена, переполнение — ошибка.
fn start_writer<W: Write + Send + 'static>(mut stdin: W) -> (SyncSender<String>, Receiver<String>) {
    let (tx, rx) = sync_channel::<String>(256);
    let (errors, error_rx) = channel();
    std::thread::spawn(move || {
        while let Ok(body) = rx.recv() {
            if let Err(e) = write!(stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body).and_then(|_| stdin.flush()) {
                let _ = errors.send(format!("ошибка записи в сервер LSP: {}", e));
                break;
            }
        }
    });
    (tx, error_rx)
}

/// Кавычки группируют путь/аргументы; обратные слеши Windows сохраняются.
fn command_parts(command: &str) -> Result<Vec<String>, String> {
    let command = command.trim();
    if Path::new(command).is_file() {
        return Ok(vec![command.into()]);
    }
    let mut parts = Vec::new();
    let mut part = String::new();
    let mut quote = None;
    let mut started = false;
    for c in command.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => part.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started {
                    parts.push(std::mem::take(&mut part));
                    started = false;
                }
            }
            None => {
                started = true;
                part.push(c);
            }
        }
    }
    if quote.is_some() {
        return Err("незакрытая кавычка в команде сервера LSP".into());
    }
    if started {
        parts.push(part);
    }
    if parts.first().map(|p| p.is_empty()).unwrap_or(true) {
        return Err("не задана программа сервера".into());
    }
    Ok(parts)
}

fn read_message<R: BufRead>(r: &mut R) -> Option<Json> {
    let mut len = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let t = line.trim_end();
        if t.is_empty() {
            break;
        }
        if let Some(v) = t.strip_prefix("Content-Length:") {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let mut buf = vec![0u8; len?];
    r.read_exact(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    Some(json::parse(&text).unwrap_or(Json::Null))
}

impl LspClient {
    /// Запустить сервер `command` (например, `rust-analyzer` или
    /// `crates-lsp`) для проекта `root`; `language` — `languageId`
    /// документов, которые ему показываются.
    pub fn start(command: &str, root: &Path, language: &str) -> Result<LspClient, String> {
        let parts = command_parts(command)?;
        let mut child = Command::new(&parts[0])
            .args(&parts[1..])
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("не удалось запустить «{}»: {}", command, e))?;
        let stdin = child.stdin.take().ok_or("нет stdin")?;
        let (writer, write_errors) = start_writer(stdin);
        let stdout = child.stdout.take().ok_or("нет stdout")?;
        let stderr = child.stderr.take();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            while let Some(m) = read_message(&mut r) {
                if tx.send(Some(m)).is_err() {
                    return;
                }
            }
            let _ = tx.send(None);
        });
        let tail = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        if let Some(e) = stderr {
            let tail2 = tail.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(e).lines().map_while(Result::ok) {
                    let mut t = tail2.lock().unwrap();
                    t.push(line);
                    if t.len() > 20 {
                        t.remove(0);
                    }
                }
            });
        }
        let mut c = LspClient {
            child,
            writer,
            write_errors,
            transport_error: None,
            transport_failed: false,
            rx,
            next_id: 1,
            pending: HashMap::new(),
            symbol_files: HashMap::new(),
            docs: HashMap::new(),
            encoding: Encoding::Utf16,
            ready: false,
            root: root.to_path_buf(),
            language: language.to_string(),
            queued: Vec::new(),
            progress: HashMap::new(),
            stderr_tail: tail,
            has_inlay_hints: false,
            has_code_actions: false,
            has_hover: false,
        };
        let root_uri = path_to_uri(root);
        let name = root.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let caps = json::parse(
            r#"{
            "general": {"positionEncodings": ["utf-32", "utf-16"]},
            "window": {"workDoneProgress": true},
            "textDocument": {
                "synchronization": {"didSave": true, "dynamicRegistration": false},
                "publishDiagnostics": {"relatedInformation": false},
                "completion": {"completionItem": {"snippetSupport": true, "labelDetailsSupport": true,
                    "resolveSupport": {"properties": ["additionalTextEdits", "detail", "documentation"]}}, "contextSupport": true},
                "definition": {"linkSupport": true},
                "references": {},
                "hover": {"contentFormat": ["markdown", "plaintext"]},
                "inlayHint": {"dynamicRegistration": false},
                "documentSymbol": {"hierarchicalDocumentSymbolSupport": true},
                "rename": {"prepareSupport": false},
                "signatureHelp": {"signatureInformation": {"parameterInformation": {"labelOffsetSupport": true}}},
                "codeAction": {"codeActionLiteralSupport": {"codeActionKind": {"valueSet":
                    ["", "quickfix", "refactor", "refactor.extract", "refactor.inline", "refactor.rewrite", "source"]}},
                    "isPreferredSupport": true}
            },
            "workspace": {"configuration": true, "workspaceFolders": true, "inlayHint": {"refreshSupport": true}, "symbol": {},
                "workspaceEdit": {"documentChanges": true}}
        }"#,
        )
        .unwrap();
        let params = Json::obj(vec![
            ("processId", Json::i(std::process::id() as i64)),
            ("clientInfo", Json::obj(vec![("name", Json::s("TV Studio")), ("version", Json::s(env!("CARGO_PKG_VERSION")))])),
            ("rootUri", Json::s(&root_uri)),
            ("workspaceFolders", Json::Arr(vec![Json::obj(vec![("uri", Json::s(&root_uri)), ("name", Json::s(&name))])])),
            ("capabilities", caps),
        ]);
        c.request_now("initialize", params, ReqKind::Initialize);
        Ok(c)
    }

    fn send(&mut self, msg: &Json) {
        if self.transport_failed || self.transport_error.is_some() {
            return;
        }
        if let Err(e) = self.writer.try_send(msg.to_compact()) {
            self.transport_error = Some(match e {
                TrySendError::Full(_) => "сервер LSP не успевает читать сообщения: очередь отправки заполнена".into(),
                TrySendError::Disconnected(_) => "канал отправки в сервер LSP закрыт".into(),
            });
        }
    }

    /// Отправить (или отложить до готовности сервера).
    fn send_or_queue(&mut self, msg: Json) {
        if self.ready {
            self.send(&msg);
        } else {
            self.queued.push(msg);
        }
    }

    fn request_now(&mut self, method: &str, params: Json, kind: ReqKind) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        self.pending.insert(id, kind);
        let m = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("id", Json::i(id)), ("method", Json::s(method)), ("params", params)]);
        self.send(&m);
        id
    }

    fn request(&mut self, method: &str, params: Json, kind: ReqKind) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        self.pending.insert(id, kind);
        let m = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("id", Json::i(id)), ("method", Json::s(method)), ("params", params)]);
        self.send_or_queue(m);
        id
    }

    fn notify(&mut self, method: &str, params: Json) {
        let m = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("method", Json::s(method)), ("params", params)]);
        self.send_or_queue(m);
    }

    fn doc_id(p: &Path) -> Json {
        Json::obj(vec![("uri", Json::s(&path_to_uri(p)))])
    }

    /// Открыт ли документ на сервере.
    pub fn is_open(&self, p: &Path) -> bool {
        self.docs.contains_key(p)
    }

    /// Документы, открытые на сервере.
    pub fn open_docs(&self) -> Vec<PathBuf> {
        self.docs.keys().cloned().collect()
    }

    pub fn did_open(&mut self, p: &Path, text: &str) {
        self.docs.insert(p.to_path_buf(), 1);
        let item = Json::obj(vec![
            ("uri", Json::s(&path_to_uri(p))),
            ("languageId", Json::s(&self.language)),
            ("version", Json::i(1)),
            ("text", Json::s(text)),
        ]);
        self.notify("textDocument/didOpen", Json::obj(vec![("textDocument", item)]));
    }

    /// Новое содержимое документа (полная синхронизация).
    pub fn did_change(&mut self, p: &Path, text: &str) {
        let v = self.docs.get(p).copied().unwrap_or(0) + 1;
        self.docs.insert(p.to_path_buf(), v);
        let id = Json::obj(vec![("uri", Json::s(&path_to_uri(p))), ("version", Json::i(v))]);
        self.notify(
            "textDocument/didChange",
            Json::obj(vec![("textDocument", id), ("contentChanges", Json::Arr(vec![Json::obj(vec![("text", Json::s(text))])]))]),
        );
    }

    pub fn did_save(&mut self, p: &Path) {
        self.notify("textDocument/didSave", Json::obj(vec![("textDocument", Self::doc_id(p))]));
    }

    pub fn did_close(&mut self, p: &Path) {
        self.docs.remove(p);
        self.notify("textDocument/didClose", Json::obj(vec![("textDocument", Self::doc_id(p))]));
    }

    fn pos_params(p: &Path, pos: LPos) -> Vec<(&'static str, Json)> {
        vec![("textDocument", Self::doc_id(p)), ("position", pos_json(pos))]
    }

    pub fn hover(&mut self, p: &Path, pos: LPos) -> i64 {
        self.request("textDocument/hover", Json::obj(Self::pos_params(p, pos)), ReqKind::Hover)
    }

    pub fn completion(&mut self, p: &Path, pos: LPos, trigger: Option<char>) -> i64 {
        let mut v = Self::pos_params(p, pos);
        v.push((
            "context",
            match trigger {
                Some(c) => Json::obj(vec![("triggerKind", Json::i(2)), ("triggerCharacter", Json::s(&c.to_string()))]),
                None => Json::obj(vec![("triggerKind", Json::i(1))]),
            },
        ));
        self.request("textDocument/completion", Json::obj(v), ReqKind::Completion)
    }

    /// Догрузить вариант дополнения (`completionItem/resolve`) — ради
    /// `additionalTextEdits` (например, `use` для элемента из другого крейта).
    pub fn resolve_completion(&mut self, item: &Json) -> i64 {
        self.request("completionItem/resolve", item.clone(), ReqKind::CompletionResolve)
    }

    pub fn definition(&mut self, p: &Path, pos: LPos) -> i64 {
        self.request("textDocument/definition", Json::obj(Self::pos_params(p, pos)), ReqKind::Definition)
    }

    pub fn references(&mut self, p: &Path, pos: LPos) -> i64 {
        let mut v = Self::pos_params(p, pos);
        v.push(("context", Json::obj(vec![("includeDeclaration", Json::Bool(true))])));
        self.request("textDocument/references", Json::obj(v), ReqKind::References)
    }

    /// Подсказки в тексте для строк `0..lines` документа.
    pub fn inlay_hints(&mut self, p: &Path, lines: usize) -> i64 {
        let r = LRange { start: LPos::default(), end: LPos { line: lines, col: 0 } };
        self.request("textDocument/inlayHint", Json::obj(vec![("textDocument", Self::doc_id(p)), ("range", range_json(r))]), ReqKind::InlayHint)
    }

    /// Быстрые исправления для диапазона `r` с диагностиками в нём.
    pub fn code_actions(&mut self, p: &Path, r: LRange, diags: &[Diagnostic]) -> i64 {
        let d: Vec<Json> = diags
            .iter()
            .map(|d| {
                let mut v = vec![("range", range_json(d.range)), ("severity", Json::i(d.severity as i64)), ("message", Json::s(&d.message))];
                if !d.code.is_empty() {
                    v.push(("code", Json::s(&d.code)));
                }
                if !d.source.is_empty() {
                    v.push(("source", Json::s(&d.source)));
                }
                Json::obj(v)
            })
            .collect();
        let params = Json::obj(vec![
            ("textDocument", Self::doc_id(p)),
            ("range", range_json(r)),
            ("context", Json::obj(vec![("diagnostics", Json::Arr(d)), ("triggerKind", Json::i(1))])),
        ]);
        self.request("textDocument/codeAction", params, ReqKind::CodeAction)
    }

    /// Символы документа (иерархия или плоский список).
    pub fn document_symbols(&mut self, p: &Path) -> i64 {
        let id = self.request("textDocument/documentSymbol", Json::obj(vec![("textDocument", Self::doc_id(p))]), ReqKind::DocumentSymbol);
        self.symbol_files.insert(id, p.to_path_buf());
        id
    }

    /// Символы проекта по запросу (`query` — часть имени).
    pub fn workspace_symbols(&mut self, query: &str) -> i64 {
        self.request("workspace/symbol", Json::obj(vec![("query", Json::s(query))]), ReqKind::WorkspaceSymbol)
    }

    /// Переименовать символ в позиции `pos` в `new_name`.
    pub fn rename(&mut self, p: &Path, pos: LPos, new_name: &str) -> i64 {
        let mut v = Self::pos_params(p, pos);
        v.push(("newName", Json::s(new_name)));
        self.request("textDocument/rename", Json::obj(v), ReqKind::Rename)
    }

    /// Подсказка сигнатуры для позиции внутри скобок вызова.
    pub fn signature_help(&mut self, p: &Path, pos: LPos) -> i64 {
        self.request("textDocument/signatureHelp", Json::obj(Self::pos_params(p, pos)), ReqKind::SignatureHelp)
    }

    /// Ответить на запрос сервера.
    fn reply(&mut self, id: &Json, result: Json) {
        let m = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("id", id.clone()), ("result", result)]);
        self.send(&m);
    }

    /// Забрать события от сервера.
    pub fn poll(&mut self) -> Vec<LspEvent> {
        let mut out = Vec::new();
        if self.transport_failed {
            return out;
        }
        if let Some(error) = self.transport_error.take().or_else(|| self.write_errors.try_recv().ok()) {
            self.transport_failed = true;
            self.ready = false;
            self.pending.clear();
            self.queued.clear();
            let _ = self.child.kill();
            out.push(LspEvent::Message(error));
            out.push(LspEvent::Exited);
            return out;
        }
        while let Ok(m) = self.rx.try_recv() {
            let Some(m) = m else {
                out.push(LspEvent::Exited);
                break;
            };
            self.handle(m, &mut out);
        }
        out
    }

    fn handle(&mut self, m: Json, out: &mut Vec<LspEvent>) {
        let method = m.str("method");
        let id = m.get("id").cloned();
        // Запрос сервера к клиенту.
        if let (false, Some(id)) = (method.is_empty(), &id) {
            let id = id.clone();
            let result = match method.as_str() {
                // Настройки: по одной «по умолчанию» на каждый запрошенный раздел.
                // rust-analyzer ждёт null; crates-lsp разбирает раздел как
                // объект настроек — пустой значит «по умолчанию».
                "workspace/configuration" => {
                    let dflt = if self.language == "rust" { Json::Null } else { Json::obj(vec![]) };
                    Json::Arr(m.get("params").map(|p| p.arr("items")).unwrap_or(&[]).iter().map(|_| dflt.clone()).collect())
                }
                // Подсказки устарели (crates-lsp получил версии с crates.io).
                "workspace/inlayHint/refresh" => {
                    out.push(LspEvent::RefreshHints);
                    Json::Null
                }
                _ => Json::Null,
            };
            self.reply(&id, result);
            return;
        }
        // Уведомление.
        if !method.is_empty() {
            let params = m.get("params").cloned().unwrap_or(Json::Null);
            match method.as_str() {
                "textDocument/publishDiagnostics" => {
                    let (path, items) = parse_diagnostics(&params);
                    out.push(LspEvent::Diagnostics { path, items });
                }
                "$/progress" => {
                    let token = match params.get("token") {
                        Some(Json::Str(s)) => s.clone(),
                        Some(Json::Num(n)) => n.to_string(),
                        _ => String::new(),
                    };
                    let v = params.get("value").cloned().unwrap_or(Json::Null);
                    match v.str("kind").as_str() {
                        "begin" => {
                            let t = v.str("title");
                            self.progress.insert(token, t.clone());
                            out.push(LspEvent::Progress { title: t, percent: v.get("percentage").and_then(|x| x.as_i64()), done: false });
                        }
                        "report" => {
                            let t = self.progress.get(&token).cloned().unwrap_or_default();
                            let msg = v.str("message");
                            let title = if msg.is_empty() { t } else { format!("{} {}", t, msg) };
                            out.push(LspEvent::Progress { title, percent: v.get("percentage").and_then(|x| x.as_i64()), done: false });
                        }
                        "end" => {
                            let t = self.progress.remove(&token).unwrap_or_default();
                            out.push(LspEvent::Progress { title: t, percent: None, done: self.progress.is_empty() });
                        }
                        _ => {}
                    }
                }
                "window/showMessage" => out.push(LspEvent::Message(params.str("message"))),
                "window/logMessage" if params.int("type", 4) == 1 => out.push(LspEvent::Message(params.str("message"))),
                _ => {}
            }
            return;
        }
        // Ответ на наш запрос.
        let Some(id) = id.and_then(|i| i.as_i64()) else { return };
        let kind = self.pending.remove(&id).unwrap_or(ReqKind::Other);
        if let Some(err) = m.get("error") {
            out.push(LspEvent::Error { id, message: err.str("message") });
            return;
        }
        let result = m.get("result").cloned().unwrap_or(Json::Null);
        match kind {
            ReqKind::Initialize => {
                let caps = result.get("capabilities").cloned().unwrap_or(Json::Null);
                self.encoding = match caps.str("positionEncoding").as_str() {
                    "utf-32" => Encoding::Utf32,
                    "utf-8" => Encoding::Utf8,
                    _ => Encoding::Utf16,
                };
                let has = |k: &str| matches!(caps.get(k), Some(Json::Bool(true)) | Some(Json::Obj(_)));
                self.has_inlay_hints = has("inlayHintProvider");
                self.has_code_actions = has("codeActionProvider");
                self.has_hover = has("hoverProvider");
                self.ready = true;
                let init = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("method", Json::s("initialized")), ("params", Json::obj(vec![]))]);
                self.send(&init);
                for q in std::mem::take(&mut self.queued) {
                    self.send(&q);
                }
                let name = result.get("serverInfo").map(|s| format!("{} {}", s.str("name"), s.str("version"))).unwrap_or_default();
                out.push(LspEvent::Ready { name: name.trim().to_string() });
            }
            ReqKind::Completion => {
                out.push(LspEvent::Completion { id, items: parse_completion(&result), incomplete: result.bool("isIncomplete", false) })
            }
            ReqKind::Hover => {
                let (text, markdown) = parse_hover(&result);
                out.push(LspEvent::Hover { id, text, markdown });
            }
            ReqKind::CompletionResolve => out.push(LspEvent::CompletionResolved { id, edits: parse_text_edits(result.arr("additionalTextEdits")) }),
            ReqKind::Definition | ReqKind::References => out.push(LspEvent::Locations { id, items: parse_locations(&result) }),
            ReqKind::InlayHint => out.push(LspEvent::InlayHints { id, items: parse_inlay_hints(&result) }),
            ReqKind::CodeAction => out.push(LspEvent::CodeActions { id, items: parse_code_actions(&result) }),
            ReqKind::DocumentSymbol => {
                let file = self.symbol_files.remove(&id);
                out.push(LspEvent::Symbols { id, items: parse_symbols(&result, file.as_deref()) })
            }
            ReqKind::WorkspaceSymbol => out.push(LspEvent::Symbols { id, items: parse_symbols(&result, None) }),
            ReqKind::Rename => out.push(LspEvent::Rename { id, edits: parse_workspace_edit(&result) }),
            ReqKind::SignatureHelp => out.push(LspEvent::Signature { id, text: parse_signature(&result) }),
            ReqKind::Shutdown | ReqKind::Other => {}
        }
    }

    /// Вид запроса по номеру (пока не пришёл ответ).
    pub fn pending_kind(&self, id: i64) -> Option<ReqKind> {
        self.pending.get(&id).copied()
    }

    /// Вежливо остановить сервер (shutdown → exit), затем — принудительно.
    pub fn stop(mut self) {
        if self.ready {
            let id = self.next_id;
            self.pending.insert(id, ReqKind::Shutdown);
            let m = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("id", Json::i(id)), ("method", Json::s("shutdown")), ("params", Json::Null)]);
            self.send(&m);
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_millis(500) {
                if let Ok(Some(m)) = self.rx.recv_timeout(Duration::from_millis(50)) {
                    if m.get("id").and_then(|i| i.as_i64()) == Some(id) {
                        break;
                    }
                }
            }
            let e = Json::obj(vec![("jsonrpc", Json::s("2.0")), ("method", Json::s("exit")), ("params", Json::Null)]);
            self.send(&e);
        }
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_millis(500) {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }

    /// Жив ли процесс сервера.
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

#[cfg(test)]
mod tests;

/// Hover contents: MarkupContent, MarkedString or MarkedString[].
pub fn parse_hover(result: &Json) -> (String, bool) {
    // MarkedString без kind по протоколу содержит Markdown; объект language/value
    // означает код. Явный plaintext всегда сохраняется без интерпретации.
    fn legacy(j: &Json) -> String {
        match j {
            Json::Str(s) => s.clone(),
            Json::Arr(a) => a.iter().map(legacy).filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join("\n\n"),
            Json::Obj(_) if j.get("language").is_some() => {
                let value = j.str("value");
                let longest = value.split(|c| c != '`').map(str::len).max().unwrap_or(0);
                let fence = "`".repeat((longest + 1).max(3));
                format!("{fence}\n{value}\n{fence}")
            }
            Json::Obj(_) => j.str("value"),
            _ => String::new(),
        }
    }
    let contents = result.get("contents").unwrap_or(&Json::Null);
    (legacy(contents), contents.str("kind") != "plaintext")
}
