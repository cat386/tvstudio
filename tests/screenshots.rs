//! Снимки экрана для руководства пользователя (`docs/guide.md`).
//!
//! Среда работает на «невидимом» терминале, как в остальных тестах, а
//! экран (`Program::screen()`: символы и цвета каждой клетки) пишется в
//! `docs/screens/*.svg` через `ScreenBuffer::to_svg` — в цвете, с
//! векторными рамками. `docs/tools/build_pdf.py` запускает эти тесты и
//! собирает PDF руководства.
//!
//! Запуск (долгий: собирает и тестирует маленькие проекты cargo):
//!
//! ```text
//! cargo test --test screenshots -- --ignored
//! ```

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

use tvision::drawbuf::ScreenBuffer;
use tvision::platform::{Backend, RawEvent};
use tvision::*;
use tvstudio::cmds::*;
use tvstudio::codeedit::CodeWindow;
use tvstudio::dialogs::Config;
use tvstudio::ide::{menu_bar, status_line, Ide};
use tvstudio::model::{
    Action, AppModel, CommandDef, DataEditor, DataField, DataKind, DataTable, Dependency, Form, Kind, MenuNode, Project, StatusEntry,
};
use tvstudio::props::Prop;

const W: i32 = 100;
const H: i32 = 30;

/// Терминал, который запоминает кадры. Когда ввод кончился, а снимок
/// модального окна заказан (`budget`), он снимает экран и «нажимает» Esc —
/// диалог закрывается, сценарий идёт дальше.
struct Camera {
    frame: Option<ScreenBuffer>,
    idle: usize,
    budget: Rc<Cell<usize>>,
    shots: Rc<RefCell<Vec<ScreenBuffer>>>,
}

impl Backend for Camera {
    fn size(&self) -> Point {
        Point::new(W, H)
    }
    fn read(&mut self, _t: Duration) -> Option<RawEvent> {
        self.idle += 1;
        if self.idle > 3 && self.budget.get() > 0 {
            self.idle = 0;
            self.budget.set(self.budget.get() - 1);
            if let Some(f) = &self.frame {
                self.shots.borrow_mut().push(f.clone());
            }
            return Some(RawEvent::Key(KeyEvent::new(Key::Esc, Mods::NONE)));
        }
        None
    }
    fn flush(&mut self, screen: &ScreenBuffer, _c: Option<Point>, _i: bool) {
        self.frame = Some(screen.clone());
    }
    fn last_frame(&self) -> Option<&ScreenBuffer> {
        self.frame.as_ref()
    }
}

struct Studio {
    app: Program,
    ide: Ide,
    budget: Rc<Cell<usize>>,
    shots: Rc<RefCell<Vec<ScreenBuffer>>>,
}

impl Studio {
    fn new(args: Vec<String>, cfg: Config) -> Studio {
        let budget = Rc::new(Cell::new(0));
        let shots = Rc::new(RefCell::new(Vec::new()));
        let cam = Camera { frame: None, idle: 0, budget: budget.clone(), shots: shots.clone() };
        let mut app = Program::new(Box::new(cam), Some(menu_bar()), Some(status_line()));
        let mut ide = Ide::new(cfg, true);
        ide.startup(&mut app, args);
        let mut s = Studio { app, ide, budget, shots };
        s.pump();
        s
    }

    fn pump(&mut self) {
        for _ in 0..3 {
            self.app.pump(&mut self.ide);
        }
    }

    fn keys(&mut self, text: &str) {
        for c in text.chars() {
            self.app.put_event(Event::KeyDown(KeyEvent::new(Key::Char(c), Mods::NONE)));
        }
    }

    fn key(&mut self, k: KeyEvent) {
        self.app.put_event(Event::KeyDown(k));
    }

    fn cmd(&mut self, c: u16) {
        self.app.put_event(Event::command_event(c));
    }

    /// Снимок обычного экрана (без модального окна).
    fn shot(&mut self, name: &str) {
        self.pump();
        self.app.redraw();
        save(name, self.app.screen());
    }

    /// Снимок модального окна: события уже в очереди; когда они кончатся,
    /// камера снимет экран и закроет окно.
    fn modal(&mut self, name: &str) {
        self.shots.borrow_mut().clear();
        self.budget.set(1);
        self.pump();
        self.budget.set(0);
        let shot = self.shots.borrow().first().cloned().unwrap_or_else(|| panic!("{name}: модальное окно не открылось"));
        save(name, &shot);
    }

    /// Снимок модального окна, которое откроется не сразу (ответ сервера,
    /// фоновая задача): камера закрывает и лишние окна, берётся снимок,
    /// где есть `marker`.
    fn modal_until(&mut self, name: &str, marker: &str) {
        self.shots.borrow_mut().clear();
        self.budget.set(6);
        let has = |b: &ScreenBuffer| b.to_text().contains(marker);
        let t0 = Instant::now();
        while !self.shots.borrow().iter().any(has) && t0.elapsed() < Duration::from_secs(20) {
            self.app.pump(&mut self.ide);
            std::thread::sleep(Duration::from_millis(20));
        }
        self.budget.set(0);
        let all = self.shots.borrow().clone();
        let shot = all.iter().find(|b| has(b)).cloned().unwrap_or_else(|| panic!("{name}: нет окна с «{marker}»"));
        save(name, &shot);
    }

    /// Крутить цикл, пока идёт фоновая задача cargo или Git.
    fn wait_jobs(&mut self) {
        let t0 = Instant::now();
        loop {
            self.pump();
            let busy = self.ide.job.is_some() || self.app.screen_text().contains("…");
            if !busy || t0.elapsed() > Duration::from_secs(240) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.pump();
    }

    fn wait(&mut self, what: impl Fn(&Studio) -> bool) {
        let t0 = Instant::now();
        while !what(self) && t0.elapsed() < Duration::from_secs(20) {
            self.pump();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(what(self), "не дождались состояния:\n{}", self.app.screen_text());
    }
}

fn out_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs").join("screens")
}

/// Экран — в `docs/screens/имя.svg`.
fn save(name: &str, s: &ScreenBuffer) {
    std::fs::create_dir_all(out_dir()).unwrap();
    std::fs::write(out_dir().join(format!("{name}.svg")), s.to_svg()).unwrap();
}

fn tvision_path() -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("tvision-rs").canonicalize().unwrap().display().to_string()
}

fn temp(name: &str) -> PathBuf {
    // Каталог внутри target, а не системный временный: путь попадает на
    // снимки и не должен выдавать имя пользователя.
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("screens").join(name);
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base
}

fn config() -> Config {
    Config { lsp_enabled: false, ..Config::default() }
}

/// Настройки студии — во временный файл: съёмка не должна трогать
/// настоящий `tvstudio.json` пользователя (недавние проекты и т. п.).
fn isolate_config() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("screens");
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("TVSTUDIO_CONFIG", dir.join("tvstudio.json"));
}

/// Путь без префикса `\\?\`, который добавляет `canonicalize` в Windows.
fn plain(p: &str) -> String {
    p.strip_prefix(r"\\?\").unwrap_or(p).to_string()
}

fn git(dir: &Path, args: &[&str]) {
    assert!(Command::new("git").current_dir(dir).args(args).status().unwrap().success(), "git {args:?}");
}

#[test]
#[ignore]
fn guide_screenshots() {
    isolate_config();
    locale::set_language(locale::Language::Ru);

    // --- Стартовая страница -------------------------------------------
    let mut s = Studio::new(vec![], config());
    s.shot("start");

    // --- Проект с формой: дизайнер, инспектор, дерево -----------------
    let base = temp("sklad");
    let mut p = Project::create(&base, "sklad", &Dependency::Path(tvision_path())).unwrap();
    let mut f = Form::new("login", "Вход");
    (f.w, f.h) = (46, 14);
    let mut label = f.new_control(Kind::Label, 3, 2);
    label.text = "~П~ароль".into();
    let mut pw = f.new_control(Kind::InputLine, 14, 2);
    pw.name = "password".into();
    pw.password = true;
    pw.text = "секрет".into();
    label.link = "password".into();
    let mut vol = f.new_control(Kind::Slider, 14, 4);
    vol.name = "volume".into();
    vol.text = "%".into();
    let mut date = f.new_control(Kind::DatePicker, 14, 6);
    date.name = "day".into();
    date.text = "2026-12-03".into();
    let mut l2 = f.new_control(Kind::Label, 3, 4);
    l2.text = "~Г~ромкость".into();
    l2.link = "volume".into();
    let mut l3 = f.new_control(Kind::Label, 3, 6);
    l3.text = "~Д~ата".into();
    l3.link = "day".into();
    let mut ok = f.new_control(Kind::Button, 17, 10);
    ok.default = true;
    f.controls.extend([label, pw, l2, vol, l3, date, ok]);
    f.save(&p.form_path("login")).unwrap();
    p.forms.push("login".into());
    p.save().unwrap();
    let mut s = Studio::new(vec![p.file().display().to_string()], config());
    s.ide.open_form(&mut s.app, "login");
    s.shot("designer");

    // --- Палитра команд, переход к файлу, замена в файлах ---------------
    s.key(kb::ctrl_f(10));
    s.keys("сохр");
    s.modal("palette");
    s.key(kb::ctrl('P'));
    s.keys("ma");
    s.modal("goto_file");
    s.cmd(CM_REPLACE_FILES);
    s.keys("Товар");
    s.key(KeyEvent::new(Key::Tab, Mods::NONE));
    s.keys("Изделие");
    s.modal("replace_in_files");
    s.cmd(CM_BUILD_OPTS);
    s.modal("build_options");
    s.cmd(CM_OPTIONS);
    s.modal("options");
    s.cmd(CM_GIT_CLONE);
    s.modal("git_clone");

    // --- Тест под курсором, точка останова, уведомление -----------------
    let base = temp("tests");
    let mut p = Project::create_rust(&base, "demo").unwrap();
    let main = p.dir.join("src").join("main.rs");
    std::fs::write(
        &main,
        "fn main() {\n    println!(\"{}\", double(21));\n}\n\nfn double(x: i32) -> i32 {\n    x * 2\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn doubles() {\n        assert_eq!(double(2), 4);\n    }\n\n    #[test]\n    fn fails() {\n        assert_eq!(double(2), 5);\n    }\n}\n",
    )
    .unwrap();
    std::fs::write(p.dir.join("Cargo.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n").unwrap();
    p.breakpoints = vec![("src/main.rs".into(), 15)];
    p.save().unwrap();
    let mut s = Studio::new(vec![p.file().display().to_string()], config());
    let win = s.ide.open_file(&mut s.app, &main, None).unwrap();
    s.app.find_mut::<CodeWindow>(win).unwrap().goto(19, 9);
    s.app.focus(win);
    s.key(kb::f(7));
    s.wait_jobs();
    s.shot("tests");

    // --- Найти в файлах: места — в «Сообщениях» --------------------------
    s.app.clear_toasts();
    s.cmd(CM_FIND_FILES);
    s.keys("double");
    s.key(KeyEvent::new(Key::Enter, Mods::NONE));
    s.wait_jobs();
    s.wait(|s| s.app.screen_text().contains("›"));
    s.app.clear_toasts();
    s.shot("find_files");

    // --- Зависимости --------------------------------------------------
    std::fs::write(
        p.dir.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\nanyhow = \"1.0\"\nserde = { version = \"1\", features = [\"derive\"] }\n\n[dev-dependencies]\ntempfile = \"3\"\n",
    )
    .unwrap();
    s.app.clear_toasts();
    s.cmd(CM_DEPENDENCIES);
    s.modal("dependencies");

    // --- Git: панель изменений и сравнение версий -----------------------
    git(&p.dir, &["init", "-q", "-b", "main"]);
    git(&p.dir, &["config", "--local", "user.name", "TV Studio"]);
    git(&p.dir, &["config", "--local", "user.email", "tvstudio@example.invalid"]);
    git(&p.dir, &["config", "--local", "commit.gpgsign", "false"]);
    git(&p.dir, &["add", "."]);
    git(&p.dir, &["commit", "-q", "-m", "Начало"]);
    let changed =
        std::fs::read_to_string(&main).unwrap().replace("double(21)", "double(20) + 2").replace("    x * 2\n", "    // Удвоение.\n    x * 2\n");
    std::fs::write(&main, changed).unwrap();
    s.cmd(CM_GIT_SHOW);
    s.wait(|s| s.app.screen_text().contains("Изменён  src/main.rs"));
    s.app.clear_toasts();
    s.shot("git_panel");
    s.cmd(CM_GIT_DIFF);
    s.modal_until("git_compare", "индекс ↔ рабочая копия");

    // --- Ошибка компиляции: окно «Ошибки и предупреждения» --------------
    let base = temp("problems");
    let p = Project::create_rust(&base, "demo").unwrap();
    let file = p.dir.join("src").join("main.rs");
    std::fs::write(
        &file,
        "fn main() {
    let total = 2 + 3;
    println!(\"{}\", totl);
}
",
    )
    .unwrap();
    let mut s = Studio::new(vec![p.file().display().to_string()], config());
    s.ide.open_file(&mut s.app, &file, None).unwrap();
    s.cmd(CM_CHECK);
    s.wait_jobs();
    s.cmd(CM_SHOW_PROBLEMS);
    s.pump();
    s.wait(|s| s.app.screen_text().contains("totl"));
    s.app.clear_toasts();
    s.shot("problems");
    drop(s);

    // --- LSP: символы файла и подсказка сигнатуры (учебный сервер) -------
    let base = temp("lsp");
    let p = Project::create_rust(&base, "demo").unwrap();
    let file = p.dir.join("src").join("main.rs");
    std::fs::write(
        &file,
        "fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n\nfn helper() -> i32 {\n    1\n}\n\nfn main() {\n    let x = helper();\n    \n}\n",
    )
    .unwrap();
    let cfg = Config { lsp_command: env!("CARGO_BIN_EXE_tvs-fake-lsp").into(), toml_lsp_command: String::new(), ..Config::default() };
    let mut s = Studio::new(vec![p.file().display().to_string()], cfg);
    let win = s.ide.open_file(&mut s.app, &file, None).unwrap();
    s.wait(|s| s.ide.lsp.as_ref().is_some_and(|c| c.ready));
    s.app.find_mut::<CodeWindow>(win).unwrap().goto(11, 5);
    s.app.focus(win);
    s.keys("add(1, ");
    s.wait(|s| s.ide.lsp_state.hint.borrow().contains("‹b: i32›"));
    // Список дополнения, открытый набором, закрываем — подсказка остаётся.
    s.key(KeyEvent::new(Key::Esc, Mods::NONE));
    s.pump();
    s.wait(|s| s.ide.lsp_state.hint.borrow().contains("‹b: i32›"));
    s.shot("signature");
    s.key(kb::ctrl_f(12));
    s.modal_until("symbols", "Символ в файле");
    s.ide.shutdown(&mut s.app);
}

// ======================================================================
// Учебный проект «Склад» по шагам (глава «Что строим»)
// ======================================================================

/// Новая форма — так же, как её создаёт «Форма → Новая форма» (с кнопками
/// OK / Отмена у диалога и «Закрыть» у окна).
fn new_form(name: &str, title: &str, w: i32, h: i32, window: bool) -> Form {
    let v = Value::List(vec![
        Value::Str(name.into()),
        Value::Str(title.into()),
        Value::Str(w.to_string()),
        Value::Str(h.to_string()),
        Value::U32(u32::from(window)),
    ]);
    tvstudio::dialogs::read_new_form(&v, &[]).unwrap()
}

/// Добавить элемент и задать свойства так, как их вводят в Инспекторе.
fn put(f: &mut Form, kind: Kind, name: &str, (x, y, w, h): (i32, i32, i32, i32), props: &[(Prop, &str)]) {
    let mut c = f.new_control(kind, x, y);
    c.name = name.into();
    (c.w, c.h) = (w, h);
    // Кнопки формы держим последними, как в дизайнере.
    let at = f.controls.iter().position(|c| c.kind == Kind::Button).unwrap_or(f.controls.len());
    f.controls.insert(at, c);
    for (p, v) in props {
        // Строки таблицы — многострочный текст (как в диалоге свойств),
        // остальное — одной строкой, как в Инспекторе.
        let r = if *p == Prop::Text && kind == Kind::Table {
            tvstudio::props::set_full(f, Some(at), *p, v)
        } else {
            tvstudio::props::set(f, Some(at), *p, v)
        };
        r.unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

/// Метка, связанная с полем.
fn label(f: &mut Form, text: &str, (x, y): (i32, i32), link: &str) {
    // Метка рисует текст с отступом в одну клетку.
    let w = text.chars().filter(|&c| c != '~').count() as i32 + 1;
    let name = format!("l_{link}");
    put(f, Kind::Label, &name, (x, y, w, 1), &[(Prop::Text, text), (Prop::Link, link)]);
}

/// Модель «Склада» из шага 2: команды, меню, строка состояния.
fn sklad_model(app: &mut AppModel) {
    app.title = "Склад".into();
    app.russian = true;
    let cmd = |name: &str, value: u16, action: Action, comment: &str| CommandDef { name: name.into(), value, action, comment: comment.into() };
    app.commands = vec![
        cmd("ABOUT", 100, Action::Form("about".into()), "окно «О программе»"),
        cmd("GOODS", 101, Action::None, "окно «Товары» с данными"),
        cmd("SUPPLIERS", 102, Action::None, "окно «Поставщики»"),
        cmd("CATEGORIES", 103, Action::None, "дерево категорий"),
        cmd("JOURNAL", 104, Action::None, "журнал операций"),
        cmd("FIND", 105, Action::None, "поиск товара"),
        cmd("SETTINGS", 106, Action::None, "диалог «Настройки»"),
        cmd("EXPORT", 107, Action::None, "выгрузка с полосой выполнения"),
        cmd("GOOD_ADD", 110, Action::None, "добавить товар"),
        cmd("GOOD_EDIT", 111, Action::None, "изменить товар"),
        cmd("GOOD_DEL", 112, Action::None, "удалить товар"),
        cmd("SUP_ADD", 113, Action::None, "добавить поставщика"),
        cmd("SUP_EDIT", 114, Action::None, "изменить поставщика"),
        cmd("SUP_DEL", 115, Action::None, "удалить поставщика"),
    ];
    let item = |t: &str, c: &str, k: &str| MenuNode::Item { title: t.into(), command: c.into(), key: k.into(), help: 0 };
    let sub = |t: &str, children: Vec<MenuNode>| MenuNode::Sub { title: t.into(), key: String::new(), help: 0, children };
    app.menu = vec![
        sub("~Ф~айл", vec![item("~Э~кспорт...", "EXPORT", ""), MenuNode::Separator, item("В~ы~ход", "cm::QUIT", "Alt+X")]),
        sub("~П~равка", vec![item("~Н~айти...", "FIND", "Ctrl+F")]),
        sub("~С~правочники", vec![item("~Т~овары", "GOODS", "F3"), item("~П~оставщики", "SUPPLIERS", ""), item("~К~атегории", "CATEGORIES", "")]),
        sub("С~е~рвис", vec![item("~Н~астройки...", "SETTINGS", "")]),
        sub(
            "~О~кно",
            vec![
                item("~Ж~урнал", "JOURNAL", ""),
                MenuNode::Separator,
                item("~С~ледующее", "cm::NEXT", "F6"),
                item("~З~акрыть", "cm::CLOSE", "Alt+F3"),
            ],
        ),
        sub("Спр~а~вка", vec![item("~О~ программе", "ABOUT", "")]),
    ];
    let st = |t: &str, k: &str, c: &str| StatusEntry { text: t.into(), key: k.into(), command: c.into() };
    app.status = vec![
        st("~Alt+X~ Выход", "Alt+X", "cm::QUIT"),
        st("~F3~ Товары", "F3", "GOODS"),
        st("~Ctrl+F~ Поиск", "Ctrl+F", "FIND"),
        st("~F10~ Меню", "F10", "cm::MENU"),
    ];
}

/// Диалог «Товар» из шага 3; `upto` — сколько полей уже расставлено.
fn good_edit(upto: usize) -> Form {
    let mut f = new_form("good_edit", "Товар", 60, 20, false);
    f.x = 2;
    f.y = 1;
    type Step = fn(&mut Form);
    let steps: [Step; 8] = [
        |f| {
            put(f, Kind::InputLine, "name", (16, 2, 40, 1), &[(Prop::MaxLen, "80")]);
            label(f, "~Н~аименование:", (2, 2), "name");
        },
        |f| {
            put(f, Kind::InputLine, "sku", (16, 4, 12, 1), &[(Prop::Validator, "picture:###-####")]);
            label(f, "~А~ртикул:", (2, 4), "sku");
        },
        |f| {
            put(f, Kind::ComboBox, "category", (16, 6, 30, 1), &[(Prop::Items, "Электроника | Химия | Продукты | Канцтовары")]);
            label(f, "~К~атегория:", (2, 6), "category");
        },
        |f| {
            put(f, Kind::InputLine, "qty", (16, 8, 10, 1), &[(Prop::Validator, "range:0..100000")]);
            label(f, "К~о~л-во:", (2, 8), "qty");
        },
        |f| {
            put(f, Kind::InputLine, "price", (40, 8, 14, 1), &[(Prop::Validator, "filter:0123456789.")]);
            label(f, "~Ц~ена:", (33, 8), "price");
        },
        |f| {
            put(f, Kind::RadioButtons, "unit", (3, 11, 14, 3), &[(Prop::Items, "шт | кг | л")]);
            label(f, "~Е~д. изм.", (2, 10), "unit");
        },
        |f| put(f, Kind::CheckBoxes, "flags", (20, 11, 24, 3), &[(Prop::Items, "Под заказ | Скидка | Снят с продажи")]),
        |f| {
            put(f, Kind::Memo, "note", (16, 14, 40, 2), &[(Prop::Scrollbar, "да")]);
            label(f, "~П~римечание:", (2, 14), "note");
        },
    ];
    for s in steps.iter().take(upto) {
        s(&mut f);
    }
    f
}

/// Окно «Товары» из шагов 4 и 5.
fn goods() -> Form {
    let mut f = new_form("goods", "Товары", 76, 20, true);
    (f.x, f.y) = (0, 1);
    for (p, v) in [(Prop::FormNumber, "1"), (Prop::FormResizable, "да"), (Prop::FormPalette, "синий")] {
        tvstudio::props::set(&mut f, None, p, v).unwrap();
    }
    put(
        &mut f,
        Kind::Table,
        "table",
        (2, 1, 72, 14),
        &[
            (Prop::Items, "Наименование:28 | Артикул:10 | Кол-во:8 | Цена:10 | Ед.:6"),
            (Prop::Text, "Чайник | 123-4567 | 12 | 2490 | шт"),
            (Prop::Header, "да"),
            (Prop::Grid, "да"),
            (Prop::Scrollbar, "да"),
        ],
    );
    put(&mut f, Kind::Line, "sep", (1, 16, 74, 1), &[(Prop::ToFrame, "да")]);
    let close = f.controls.iter().position(|c| c.name == "close").unwrap();
    (f.controls[close].x, f.controls[close].y) = (60, 17);
    for (i, (name, text, cmd)) in
        [("add", "~Д~обавить", "GOOD_ADD"), ("edit", "~И~зменить", "GOOD_EDIT"), ("del", "~У~далить", "GOOD_DEL")].into_iter().enumerate()
    {
        put(&mut f, Kind::Button, name, (3 + 15 * i as i32, 17, 13, 2), &[(Prop::Text, text), (Prop::Command, cmd)]);
    }
    let edit = f.controls.iter().position(|c| c.name == "edit").unwrap();
    f.controls[edit].default = true;
    // Кнопка «Закрыть» — последней в порядке Tab.
    let c = f.controls.remove(close);
    f.controls.push(c);
    f
}

/// Диалог «Настройки» из шага 5.4.
fn settings() -> Form {
    let mut f = new_form("settings", "Настройки", 56, 16, false);
    (f.x, f.y) = (4, 2);
    put(&mut f, Kind::RadioButtons, "theme", (3, 2, 20, 3), &[(Prop::Items, "~С~иняя | С~е~рая | ~Б~ирюзовая")]);
    label(&mut f, "~Т~ема", (3, 1), "theme");
    // «Вертикальная» меняет ширину и высоту местами: 9×1 станет 1×9
    // (до строки 9, где горизонтальная линия — на стыке будет ┴).
    put(&mut f, Kind::Line, "vsep", (26, 1, 9, 1), &[(Prop::Vertical, "да")]);
    put(&mut f, Kind::ListBox, "currency", (29, 2, 24, 4), &[(Prop::Items, "RUB | USD | EUR | CNY")]);
    label(&mut f, "~В~алюта", (29, 1), "currency");
    put(&mut f, Kind::Line, "hsep", (1, 9, 54, 1), &[(Prop::ToFrame, "да")]);
    put(&mut f, Kind::CheckBoxes, "opts", (3, 10, 40, 3), &[(Prop::Items, "~А~втосохранение | ~П~одтверждать удаление | Вести ~ж~урнал")]);
    f
}

/// Дерево категорий (шаг 5.2): нужно, чтобы команда CATEGORIES открывала форму.
fn categories() -> Form {
    let mut f = new_form("categories", "Категории", 40, 18, true);
    tvstudio::props::set(&mut f, None, Prop::FormNumber, "3").unwrap();
    put(
        &mut f,
        Kind::TreeView,
        "tree",
        (2, 1, 36, 13),
        &[
            (Prop::Items, "Все товары | >Электроника | >>Телефоны | >>Ноутбуки | >Хозтовары | >>Бытовая химия | >Продукты"),
            (Prop::Expanded, "да"),
            (Prop::Lines, "да"),
        ],
    );
    f
}

/// Таблица данных «Товары» (шаг 6.3).
fn goods_table() -> DataTable {
    let mut t = DataTable::new("goods", "Товары");
    t.file = "data/goods.json".into();
    t.number = 1;
    let mut name = DataField::new("name", "~Н~аименование", DataKind::Text);
    (name.required, name.width, name.max_len) = (true, 28, 80);
    let mut sku = DataField::new("sku", "~А~ртикул", DataKind::Text);
    (sku.width, sku.check) = (10, "picture:###-####".into());
    let mut qty = DataField::new("qty", "К~о~л-во", DataKind::Int);
    (qty.width, qty.check) = (8, "range:0..100000".into());
    let mut price = DataField::new("price", "~Ц~ена", DataKind::Real);
    price.width = 10;
    t.fields = vec![
        name,
        sku,
        qty,
        price,
        DataField::new("unit", "~Е~д.", DataKind::Choice(vec!["шт".into(), "кг".into(), "л".into()])),
        DataField::new("order", "Под ~з~аказ", DataKind::Bool),
    ];
    t
}

/// Таблица данных «Поставщики» (шаг 6.3): правка — автодиалогом.
fn suppliers_table() -> DataTable {
    let mut t = DataTable::new("suppliers", "Поставщики");
    t.file = "data/suppliers.json".into();
    t.number = 2;
    let mut name = DataField::new("name", "~Н~азвание", DataKind::Text);
    (name.required, name.width) = (true, 24);
    let mut phone = DataField::new("phone", "~Т~елефон", DataKind::Text);
    (phone.width, phone.check) = (12, "picture:###-##-##".into());
    let mut city = DataField::new("city", "~Г~ород", DataKind::Text);
    city.width = 14;
    t.fields = vec![name, phone, city, DataField::new("since", "~Д~оговор с", DataKind::Date)];
    t
}

/// Записать образцы записей в файл данных таблицы (каталог проекта).
fn fill_table(dir: &Path, t: &DataTable, rows: &[&[&str]]) {
    let model = tvstudio::datarun::open_model(dir, t).unwrap();
    let schema = model.borrow().schema().clone();
    for row in rows {
        let values = schema.fields.iter().zip(row.iter()).map(|(f, v)| f.parse(v).unwrap()).collect();
        model.borrow_mut().add(tvision::mvc::Record::new(values)).unwrap();
    }
}

/// `src/main.rs` «Склада» для снимка: обработчик из шаблона студии
/// (`ui::handle_command`, `ui::idle`). При заданной переменной SKLAD_SCREEN
/// программа запускается на невидимом терминале 100×30, открывает «Товары»
/// (F3) и сохраняет экран в файл SVG.
const SKLAD_MAIN: &str = r##"mod forms;
mod ui;

use tvision::*;

struct App;

impl AppHandler for App {
    fn handle_event(&mut self, app: &mut Program, ev: &mut Event) {
        let Some(command) = ev.command() else { return };
        if ui::handle_command(app, command) {
            ev.clear();
        }
    }

    fn idle(&mut self, app: &mut Program) {
        ui::idle(app);
    }
}

fn main() -> std::io::Result<()> {
    ui::setup();
    if let Ok(out) = std::env::var("SKLAD_SCREEN") {
        let backend = platform::HeadlessBackend::new(100, 30);
        let mut app = Program::new(Box::new(backend), Some(ui::menu_bar()), Some(ui::status_line()));
        ui::startup(&mut app);
        app.put_event(Event::KeyDown(KeyEvent::new(Key::F(3), Mods::NONE)));
        for _ in 0..4 {
            app.pump(&mut App);
        }
        app.redraw();
        return std::fs::write(out, app.screen().to_svg());
    }
    let mut app = Program::with_terminal(Some(ui::menu_bar()), Some(ui::status_line()))?;
    ui::startup(&mut app);
    app.run(&mut App);
    Ok(())
}
"##;

#[test]
#[ignore]
fn sklad_screenshots() {
    isolate_config();
    locale::set_language(locale::Language::Ru);
    let base = temp("sklad_steps");
    let tv = plain(&tvision_path());

    // --- Шаг 1: новый проект через «Файл → Новый проект» ----------------
    // Каталог по умолчанию — родитель последнего проекта из «недавних».
    std::fs::create_dir_all(base.join("prev")).unwrap();
    let cfg = || Config { recent: vec![base.join("prev").join("prev.tvsp").display().to_string()], dep_value: tv.clone(), ..config() };
    let mut s = Studio::new(vec![], cfg());
    s.cmd(CM_NEW_PROJECT);
    s.key(KeyEvent::new(Key::Tab, Mods::NONE));
    s.keys("sklad");
    s.modal("sklad_new_project");
    s.cmd(CM_NEW_PROJECT);
    s.key(KeyEvent::new(Key::Tab, Mods::NONE));
    s.keys("sklad");
    s.cmd(cm::OK);
    s.pump();
    s.wait(|s| s.app.screen_text().contains("О программе"));
    s.shot("sklad_created");
    drop(s);

    // --- Шаг 2: модель приложения --------------------------------------
    let file = base.join("sklad").join("sklad.tvsp");
    let mut p = Project::load(&file).unwrap();
    sklad_model(&mut p.app);
    p.save().unwrap();
    let mut s = Studio::new(vec![file.display().to_string()], cfg());
    s.cmd(CM_EDIT_COMMANDS);
    s.modal("sklad_commands");
    s.cmd(CM_EDIT_MENU);
    s.modal("sklad_menu");
    s.cmd(CM_EDIT_STATUS);
    s.modal("sklad_status");
    s.cmd(CM_APP_OPTIONS);
    s.modal("sklad_app_options");
    s.cmd(CM_NEW_FORM);
    s.keys("good_edit");
    s.modal("sklad_new_form");

    // --- Шаг 3: диалог «Товар» — расстановка, свойства, порядок Tab ------
    let save_form = |p: &mut Project, f: &Form| {
        f.save(&p.form_path(&f.name)).unwrap();
        if !p.forms.contains(&f.name) {
            p.forms.push(f.name.clone());
        }
        p.save().unwrap();
    };
    save_form(&mut p, &good_edit(3));
    let mut s = Studio::new(vec![file.display().to_string()], cfg());
    s.ide.open_form(&mut s.app, "good_edit");
    // Выделить «Категорию» (пятый элемент: поле, метка, поле, метка, поле).
    for _ in 0..5 {
        s.key(KeyEvent::new(Key::Tab, Mods::NONE));
    }
    s.shot("sklad_place");

    save_form(&mut p, &good_edit(8));
    let mut s = Studio::new(vec![file.display().to_string()], cfg());
    s.ide.open_form(&mut s.app, "good_edit");
    // «Артикул» — третий элемент; Enter открывает все его свойства.
    for _ in 0..3 {
        s.key(KeyEvent::new(Key::Tab, Mods::NONE));
    }
    s.key(KeyEvent::new(Key::Enter, Mods::NONE));
    s.modal("sklad_properties");
    s.cmd(CM_TABNUM);
    s.shot("sklad_tab_order");
    s.cmd(CM_TABNUM);
    s.cmd(CM_FORM_TEST);
    s.keys("Чайник электрический");
    s.key(KeyEvent::new(Key::Tab, Mods::NONE));
    s.keys("1234567");
    s.modal_until("sklad_preview", "Чайник");

    // --- Шаги 4–5: окно «Товары», «Настройки», «Категории» --------------
    save_form(&mut p, &goods());
    save_form(&mut p, &settings());
    save_form(&mut p, &categories());
    p.app.commands.iter_mut().find(|c| c.name == "CATEGORIES").unwrap().action = Action::Form("categories".into());
    p.save().unwrap();
    let mut s = Studio::new(vec![file.display().to_string()], cfg());
    s.ide.open_form(&mut s.app, "goods");
    s.shot("sklad_goods");
    s.ide.open_form(&mut s.app, "categories");
    s.shot("sklad_categories");
    s.ide.open_form(&mut s.app, "settings");
    s.pump();
    s.cmd(CM_FORM_TEST);
    s.modal_until("sklad_settings", "Валюта");
    drop(s);

    // --- Шаг 6.3: товары и поставщики — таблицы данных -------------------
    let mut goods_t = goods_table();
    let edit = goods_t.edit_form();
    save_form(&mut p, &edit);
    goods_t.editor = DataEditor::Form(edit.name.clone());
    let sup_t = suppliers_table();
    // Флажок «Создать команду, пункт меню…»: свои GOODS и SUPPLIERS
    // получают действие «таблица», в строке состояния — Ins / Enter / Del.
    assert_eq!(p.app.add_table_ui(&goods_t), "GOODS");
    assert_eq!(p.app.add_table_ui(&sup_t), "SUPPLIERS");
    p.data = vec![goods_t.clone(), sup_t.clone()];
    p.save().unwrap();
    #[rustfmt::skip]
    let goods_rows: [&[&str]; 6] = [
        &["Чайник электрический", "123-4567", "12", "2490", "шт", "0"],
        &["Ноутбук 15\"", "210-0042", "3", "64990", "шт", "1"],
        &["Средство для посуды", "305-1180", "40", "189", "л", "0"],
        &["Сахар", "410-0007", "120", "95", "кг", "0"],
        &["Тетрадь 48 л.", "502-3301", "250", "59", "шт", "0"],
        &["Телефон", "211-7788", "7", "18990", "шт", "1"],
    ];
    fill_table(&p.dir, &goods_t, &goods_rows);
    fill_table(&p.dir, &sup_t, &[&["ООО «Чайный дом»", "495-12-34", "Москва", "2025-03-01"], &["ИП Сахаров", "812-55-10", "Тверь", "2026-01-15"]]);
    let mut s = Studio::new(vec![file.display().to_string()], cfg());
    // Проект → Данные: список таблиц; Enter — таблица «Товары»; в ней
    // Tab ×7 — к списку полей, ↓ — «Артикул», Enter — его свойства.
    s.cmd(CM_EDIT_DATA);
    s.modal_until("sklad_data", "Таблицы:");
    s.cmd(CM_EDIT_DATA);
    s.key(KeyEvent::new(Key::Enter, Mods::NONE));
    s.modal_until("sklad_table", "Поля:");
    s.cmd(CM_EDIT_DATA);
    s.key(KeyEvent::new(Key::Enter, Mods::NONE));
    for _ in 0..7 {
        s.key(KeyEvent::new(Key::Tab, Mods::NONE));
    }
    s.key(KeyEvent::new(Key::Down, Mods::NONE));
    s.key(KeyEvent::new(Key::Enter, Mods::NONE));
    s.modal_until("sklad_field", "Обязательное");
    // Форма правки, созданная по таблице, — в дизайнере.
    s.ide.open_form(&mut s.app, "goods_edit");
    s.shot("sklad_goods_edit");
    // Проект → Записи таблицы: выбор таблицы, окно записей прямо в студии.
    s.cmd(CM_OPEN_RECORDS);
    s.key(KeyEvent::new(Key::Enter, Mods::NONE));
    s.pump();
    s.wait(|s| s.app.screen_text().contains("Записи: Товары"));
    s.shot("sklad_records");
    drop(s);

    // --- Шаг 6–7: собранная программа ------------------------------------
    let forms: Vec<Form> = p.forms.iter().map(|n| Form::load(&p.form_path(n)).unwrap()).collect();
    tvstudio::codegen::generate_all(&p, &forms).unwrap();
    std::fs::write(p.dir.join("src").join("main.rs"), SKLAD_MAIN).unwrap();
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("sklad_target");
    let shot = out_dir().join("sklad_running.svg");
    let st = Command::new("cargo")
        .args(["run", "--quiet"])
        .current_dir(&p.dir)
        .env("CARGO_TARGET_DIR", &target)
        .env("SKLAD_SCREEN", &shot)
        .status()
        .unwrap();
    assert!(st.success(), "«Склад» не собрался");
}

/// SQL-консоль студии на базе примера «Библиотека» (examples/data_sqlite):
/// запрос с результатом и вопрос перед изменением базы.
#[cfg(feature = "sqlite")]
#[test]
#[ignore]
fn sql_console_screenshots() {
    isolate_config();
    locale::set_language(locale::Language::Ru);
    let base = temp("sql_console");
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples").join("data_sqlite");
    let dir = base.join("library");
    std::fs::create_dir_all(dir.join("forms")).unwrap();
    std::fs::copy(src.join("data_sqlite.tvsp"), dir.join("library.tvsp")).unwrap();
    std::fs::copy(src.join("forms").join("about.tvf"), dir.join("forms").join("about.tvf")).unwrap();
    let file = dir.join("library.tvsp");
    let p = Project::load(&file).unwrap();
    let books: [&[&str]; 7] = [
        &["Евгений Онегин", "А. С. Пушкин", "1833", "стихи", "1"],
        &["Мёртвые души", "Н. В. Гоголь", "1842", "роман", "1"],
        &["Отцы и дети", "И. С. Тургенев", "1862", "роман", "0"],
        &["Преступление и наказание", "Ф. М. Достоевский", "1866", "роман", "1"],
        &["Каштанка", "А. П. Чехов", "1887", "повесть", "1"],
        &["Мастер и Маргарита", "М. А. Булгаков", "1967", "роман", "0"],
        &["Денискины рассказы", "В. Ю. Драгунский", "1959", "детское", "1"],
    ];
    fill_table(&p.dir, &p.data[0], &books);
    fill_table(&p.dir, &p.data[1], &[&["Иванова Анна", "123-45-67", "2025-09-01"], &["Петров Олег", "765-43-21", "2026-02-10"]]);
    let mut s = Studio::new(vec![file.display().to_string()], config());
    // Проект → SQL-консоль: база из таблиц проекта — первая в списке.
    s.cmd(CM_SQL_CONSOLE);
    s.key(KeyEvent::new(Key::Enter, Mods::NONE));
    s.pump();
    s.wait(|s| s.app.screen_text().contains("SQL — library.db"));
    s.keys("SELECT title, author, year FROM books WHERE year < 1900");
    s.key(KeyEvent::new(Key::Enter, Mods::NONE));
    s.pump();
    s.wait(|s| s.app.screen_text().contains("Строк: 5."));
    s.shot("sql_console");
    // Изменение — в транзакции, с вопросом «Применить / Отменить».
    for _ in 0..80 {
        s.key(KeyEvent::new(Key::Backspace, Mods::NONE));
    }
    s.keys("UPDATE books SET available = 1 WHERE year < 1900");
    s.key(KeyEvent::new(Key::Enter, Mods::NONE));
    s.modal_until("sql_console_apply", "Изменится строк");
}
