use super::cargo::wildcard;
use super::*;
use crate::json::Json;
use tvision::{Key, KeyEvent, Mods};

#[test]
fn keys() {
    assert_eq!(parse_key("Alt+X"), Some(KeyEvent::new(Key::Char('X'), Mods::ALT)));
    assert_eq!(parse_key("F10"), Some(KeyEvent::new(Key::F(10), Mods::NONE)));
    assert_eq!(parse_key("Ctrl-F5"), Some(KeyEvent::new(Key::F(5), Mods::CTRL)));
    assert_eq!(parse_key("Shift+Del"), Some(KeyEvent::new(Key::Del, Mods::SHIFT)));
    assert_eq!(parse_key("Hyper+Q"), None);
    assert_eq!(key_expr(&parse_key("alt+x").unwrap()), "KeyEvent::new(Key::Char('X'), Mods::ALT)");
}

/// Проект на Rust: только Cargo.toml, main.rs и файл проекта; тип
/// сохраняется, а старые файлы проекта без поля `kind` — tvision-rs.
#[test]
fn rust_project() {
    let base = std::env::temp_dir().join(format!("tvs_rustproj_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let p = Project::create_rust(&base, "plain").unwrap();
    assert!(!p.has_forms());
    let cargo = std::fs::read_to_string(p.dir.join("Cargo.toml")).unwrap();
    assert!(cargo.contains("name = \"plain\"") && !cargo.contains("tvision"), "{}", cargo);
    assert!(std::fs::read_to_string(p.dir.join("src/main.rs")).unwrap().contains("Hello, world!"));
    assert!(!p.dir.join("forms").exists() && !p.dir.join("src/forms").exists());
    let q = Project::load(&p.file()).unwrap();
    assert_eq!((q.kind, q.forms.len()), (ProjectKind::Rust, 0));
    assert!(Project::create_rust(&base, "plain").is_err(), "второй раз в тот же каталог");
    // Старый файл проекта (без kind) — проект tvision-rs.
    let text = std::fs::read_to_string(p.file()).unwrap();
    assert!(text.starts_with("format: tvstudio-project\nversion: "), "файл проекта — YAML:\n{}", text);
    let mut j = crate::yaml::parse_document(&text).unwrap();
    if let Json::Obj(v) = &mut j {
        v.retain(|(k, _)| k != "kind");
    }
    // …и записан в старых форматах — TOML и JSON — тоже читается.
    std::fs::write(p.file(), crate::toml::to_string(&j).unwrap()).unwrap();
    assert_eq!(Project::load(&p.file()).unwrap().kind, ProjectKind::Tvision);
    std::fs::write(p.file(), j.to_pretty()).unwrap();
    assert_eq!(Project::load(&p.file()).unwrap().kind, ProjectKind::Tvision);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn build_options_args() {
    let d = BuildOptions::default();
    assert!(d.cargo_args().is_empty() && d.is_default());
    assert_eq!(d.profile_title(), "Debug");
    let o = BuildOptions {
        profile: "release".into(),
        features: "serde, gui  log".into(),
        all_features: false,
        no_default_features: true,
        target: "x86_64-unknown-linux-musl".into(),
        package: "app".into(),
        extra: "--locked -j 4".into(),
        run_args: "--file \"мой файл.txt\" -v".into(),
        clippy: false,
        run_in_messages: false,
    };
    assert_eq!(
        o.cargo_args(),
        [
            "--release",
            "--target",
            "x86_64-unknown-linux-musl",
            "-p",
            "app",
            "--features",
            "serde,gui,log",
            "--no-default-features",
            "--locked",
            "-j",
            "4"
        ]
    );
    assert_eq!(o.profile_args(), ["--release", "--target", "x86_64-unknown-linux-musl", "-p", "app"]);
    assert_eq!(o.program_args(), ["--file", "мой файл.txt", "-v"]);
    assert_eq!(o.profile_title(), "Release");
    let c = BuildOptions { profile: "bench".into(), ..Default::default() };
    assert_eq!((c.cargo_args(), c.profile_title()), (vec!["--profile".to_string(), "bench".into()], "bench".to_string()));
    assert_eq!(BuildOptions::from_json(&o.to_json()), o);
    assert_eq!(split_args(r#"a 'b c' "d \"e\"" "" f"#), ["a", "b c", "d \"e\"", "", "f"]);
}

/// Параметры сборки сохраняются в файле проекта (раздел build — только если задан).
#[test]
fn build_options_saved() {
    let base = std::env::temp_dir().join(format!("tvs_buildopts_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut p = Project::create_rust(&base, "opts").unwrap();
    assert!(!std::fs::read_to_string(p.file()).unwrap().contains("build:"));
    p.build.profile = "release".into();
    p.build.run_args = "-x".into();
    p.save().unwrap();
    let text = std::fs::read_to_string(p.file()).unwrap();
    assert!(text.contains("build:\n  profile: release\n  run_args: '-x'\n"), "{}", text);
    assert_eq!(Project::load(&p.file()).unwrap().build, p.build);
    let _ = std::fs::remove_dir_all(&base);
}

/// Пути в Cargo.toml: без приставки `\\?\` и с прямыми косыми.
#[test]
fn cargo_paths() {
    assert_eq!(cargo_path(r"\\?\D:\a\tvision-rs"), "D:/a/tvision-rs");
    assert_eq!(cargo_path(r"\\?\UNC\srv\share\tv"), "//srv/share/tv");
    assert_eq!(cargo_path(r"D:\develop\tvision-rs"), "D:/develop/tvision-rs");
    assert_eq!(cargo_path("../tvision-rs"), "../tvision-rs");
    assert_eq!(Dependency::Path(r"\\?\C:\x".into()).cargo_line(), "tvision-rs = { path = \"C:/x\" }");
}

/// Workspace: участники по списку и шаблонам, без exclude; имена — из их
/// Cargo.toml; свой пакет в корне — по [package].
#[test]
fn workspace_layout() {
    let base = std::env::temp_dir().join(format!("tvs_ws_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mk = |rel: &str, name: &str| {
        let d = base.join(rel);
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("Cargo.toml"), format!("[package]\nname = \"{}\"\nversion = \"0.1.0\"\n", name)).unwrap();
        std::fs::write(d.join("src/lib.rs"), "").unwrap();
    };
    mk("crates/core", "my-core");
    mk("crates/ui", "my-ui");
    mk("crates/old", "my-old");
    mk("tools/gen", "gen");
    std::fs::create_dir_all(base.join("crates/not-a-crate")).unwrap();
    std::fs::write(
            base.join("Cargo.toml"),
            "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\", \"tools/gen\", \"tools/gen\", \"нет-такого\"]\nexclude = [\"crates/old\"]\n\n[workspace.dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\n",
        )
        .unwrap();
    let l = cargo_layout(&base);
    assert!(!l.package);
    let names: Vec<&str> = l.members.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, vec!["my-core", "my-ui", "gen"]);
    assert_eq!(l.members[0].dir, normalize(&base.join("crates/core")));
    // Проект на Rust из workspace: открыт lib.rs первого участника.
    let p = Project::adopt_rust(&base).unwrap();
    assert_eq!(p.open_files, vec!["crates/core/src/lib.rs".to_string()]);
    // Пакет с workspace в корне (members = ["."] и подкаталог).
    std::fs::write(base.join("Cargo.toml"), "[package]\nname = \"root\"\n\n[workspace]\nmembers = [\".\", \"tools/*\"]\n").unwrap();
    let l = cargo_layout(&base);
    assert!(l.package);
    assert_eq!(l.members.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), vec!["gen"]);
    assert!(wildcard("x-*", "x-gen") && wildcard("a?c", "abc") && !wildcard("x-*", "y-gen") && wildcard("*", "any"));
    // Ctrl+F9: участник открытого файла, если у него есть программа.
    std::fs::write(base.join("tools/gen/src/main.rs"), "fn main() {}").unwrap();
    std::fs::write(base.join("Cargo.toml"), "[workspace]\nmembers = [\"crates/*\", \"tools/*\"]\n").unwrap();
    let l = cargo_layout(&base);
    assert_eq!(l.run_package(Some(&base.join("tools/gen/src/main.rs"))).as_deref(), Some("gen"));
    assert_eq!(l.run_package(Some(&base.join("crates/core/src/lib.rs"))).as_deref(), Some("gen"), "у core нет программы — первая с программой");
    assert_eq!(l.run_package(None).as_deref(), Some("gen"));
    assert_eq!(CargoLayout::default().run_package(None), None);
    let with_root = CargoLayout { package: true, ..l };
    assert_eq!(with_root.run_package(Some(&base.join("crates/core/src/lib.rs"))), None, "корневой пакет — cargo сам");
    let _ = std::fs::remove_dir_all(&base);
}

/// Каталог с Cargo.toml берётся в проект на Rust; имя — из [package].
#[test]
fn adopt_cargo_dir() {
    assert_eq!(cargo_package_name("[package]\nname = \"my-tool\" # имя\n[dependencies]\nname = \"x\"\n").as_deref(), Some("my-tool"));
    assert_eq!(cargo_package_name("[dependencies]\nname = \"x\"\n[package]\nversion = \"1\"\nname='q'\n").as_deref(), Some("q"));
    assert_eq!(cargo_package_name("[workspace]\nmembers = [\"a\"]\n"), None);
    assert_eq!(cargo_package_name("[package]\nname.workspace = true\n"), None);

    let base = std::env::temp_dir().join(format!("tvs_adopt_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir = base.join("tool dir");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    assert!(Project::adopt_rust(&dir).unwrap_err().contains("нет Cargo.toml"));
    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"my-tool\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::write(dir.join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    let p = Project::adopt_rust(&dir).unwrap();
    assert_eq!((p.name.as_str(), p.kind), ("my-tool", ProjectKind::Rust));
    assert_eq!(p.file(), dir.join("my-tool.tvsp"));
    assert_eq!(p.open_files, vec!["src/lib.rs".to_string()]);
    assert_eq!(std::fs::read_to_string(dir.join("src/lib.rs")).unwrap(), "pub fn f() {}\n", "исходники не тронуты");
    assert!(Project::adopt_rust(&dir).is_err(), "файл проекта уже есть");
    // Workspace без [package] — имя каталога.
    let ws = base.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(ws.join("Cargo.toml"), "[workspace]\nmembers = []\n").unwrap();
    let p = Project::adopt_rust(&ws).unwrap();
    assert_eq!((p.name.as_str(), p.open_files.len()), ("ws", 0));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn form_roundtrip() {
    let mut f = about_form("Тест");
    let mut l = f.new_control(Kind::Label, 2, 2);
    l.link = "info".into();
    f.controls.push(l);
    let mut ln = f.new_control(Kind::Line, 1, 6);
    (ln.vertical, ln.double, ln.to_frame) = (true, true, true);
    f.controls.push(ln);
    let j = crate::yaml::to_string(&f.to_json());
    let g = Form::from_json(&crate::yaml::parse(&j).unwrap()).unwrap();
    assert_eq!(f, g);
    assert_eq!(f.unique_name("label"), "label2");
}

#[test]
fn app_roundtrip() {
    let a = AppModel::starter("x");
    let doc = Json::obj(vec![("app", a.to_json())]);
    let b = AppModel::from_json(crate::yaml::parse(&crate::yaml::to_string(&doc)).unwrap().get("app").unwrap());
    assert_eq!(a, b);
    assert_eq!(a.command_value("ABOUT"), Some(100));
    assert_eq!(a.command_value("cm::QUIT"), Some(1));
    assert_eq!(a.command_expr("ABOUT"), "cmd::ABOUT");
    assert_eq!(a.next_command_value(), 101);
}

#[test]
fn dependency_detect() {
    assert_eq!(Dependency::detect(" https://github.com/cat386/tvision-rs "), Some(Dependency::Git("https://github.com/cat386/tvision-rs".into())));
    assert_eq!(Dependency::detect("git@github.com:cat386/tvision-rs.git"), Some(Dependency::Git("git@github.com:cat386/tvision-rs.git".into())));
    assert_eq!(Dependency::detect("D:\\develop\\tvision-rs"), Some(Dependency::Path("D:\\develop\\tvision-rs".into())));
    assert_eq!(Dependency::detect(""), None);
    // Несуществующий путь — понятная ошибка, а не сломанный Cargo.toml.
    let base = std::env::temp_dir().join(format!("tvs_dep_{}", std::process::id()));
    let e = Project::create(&base, "x", &Dependency::Path("../нет-такой".into())).unwrap_err();
    assert!(e.contains("нет tvision-rs"), "{}", e);
    assert!(!base.join("x").exists());
}

#[test]
fn names() {
    assert!(is_ident("ok_button"));
    assert!(!is_ident("1x"));
    assert!(!is_ident("fn"));
    assert_eq!(camel("about_dialog"), "AboutDialog");
}

#[test]
fn dependencies_are_listed_from_cargo_toml() {
    let toml = "[package]\nname = \"a\"\n\n[dependencies]\nserde = { version = \"1\", features = [\"derive\"] }\nanyhow = \"1.0\"\nlocal = { path = \"../local\" }\n\n[dev-dependencies]\ntempfile = \"3\"\n";
    let deps = cargo_dependencies(toml).unwrap();
    let shown: Vec<(&str, &str, bool)> = deps.iter().map(|d| (d.name.as_str(), d.detail.as_str(), d.dev)).collect();
    assert_eq!(
        shown,
        vec![("anyhow", "1.0", false), ("local", "path: ../local", false), ("serde", "1; features: derive", false), ("tempfile", "3", true)]
    );
    assert!(cargo_dependencies("[dependencies\n").is_err());
}

#[test]
fn breakpoints_are_saved_with_the_project() {
    let base = std::env::temp_dir().join(format!("tvs_bp_model_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let mut p = Project::create_rust(&base, "bp").unwrap();
    assert!(!std::fs::read_to_string(p.file()).unwrap().contains("breakpoints"), "пустой список не пишется");
    p.breakpoints = vec![("src/main.rs".into(), 2), ("src/a b.rs".into(), 10)];
    p.save().unwrap();
    let back = Project::load(&p.file()).unwrap();
    assert_eq!(back.breakpoints, p.breakpoints);
    let _ = std::fs::remove_dir_all(&base);
}

/// Таблица «Товары» из плана «Мастера данных».
fn goods_table() -> DataTable {
    let mut t = DataTable::new("goods", "Товары");
    t.number = 1;
    let mut name = DataField::new("name", "~Н~аименование", DataKind::Text);
    name.required = true;
    name.max_len = 80;
    let mut sku = DataField::new("sku", "~А~ртикул", DataKind::Text);
    sku.check = "picture:###-####".into();
    t.fields = vec![
        name,
        sku,
        DataField::new("qty", "К~о~л-во", DataKind::Int),
        DataField::new("price", "~Ц~ена", DataKind::Real),
        DataField::new("unit", "~Е~д.", DataKind::Choice(vec!["шт".into(), "кг".into(), "л".into()])),
        DataField::new("order", "Под ~з~аказ", DataKind::Bool),
        DataField::new("since", "~Д~ата", DataKind::Date),
    ];
    t
}

/// Таблицы данных и действие «открыть таблицу» переживают запись и чтение
/// файла проекта; проект без раздела `data` читается как раньше.
#[test]
fn data_tables_round_trip() {
    let base = std::env::temp_dir().join(format!("tvs_data_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let mut p = Project::create_rust(&base, "store").unwrap();
    assert!(!std::fs::read_to_string(p.file()).unwrap().contains("data:"), "пустой раздел не пишется");
    let mut t = goods_table();
    t.editor = DataEditor::Form("good_edit".into());
    p.data.push(t.clone());
    let mut db = DataTable::new("suppliers", "Поставщики");
    db.file = "data/store.db".into();
    db.fields.push(DataField::new("name", "~И~мя", DataKind::Text));
    p.data.push(db);
    p.app.commands.push(CommandDef { name: "GOODS".into(), value: 101, action: Action::Table("goods".into()), comment: String::new() });
    p.save().unwrap();
    let text = std::fs::read_to_string(p.file()).unwrap();
    assert!(text.contains("data:") && text.contains("table:goods") && text.contains("form:good_edit"), "{text}");
    let q = Project::load(&p.file()).unwrap();
    assert_eq!(q.data, p.data);
    assert_eq!(q.app.commands.last().unwrap().action, Action::Table("goods".into()));
    assert!(!q.data[0].is_sqlite() && q.data[1].is_sqlite());
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn data_kinds_and_actions() {
    for tag in DataKind::TAGS {
        assert_eq!(DataKind::from_tag(tag, vec!["a".into()]).tag(), tag);
    }
    assert_eq!(DataKind::from_tag("что-то", vec![]), DataKind::Text);
    assert_eq!(Action::parse("table: goods"), Action::Table("goods".into()));
    assert_eq!(Action::Table("goods".into()).to_str(), "table:goods");
    assert_eq!(Action::Table("goods".into()).describe(), "открыть таблицу goods");
    assert_eq!(DataEditor::parse("form:good_edit"), DataEditor::Form("good_edit".into()));
    assert_eq!(DataEditor::parse("form:"), DataEditor::Auto);
    // Ширина столбца по умолчанию не меньше подписи («Под заказ» — 9).
    let t = goods_table();
    assert_eq!(t.fields[5].column_width(), 9);
    assert_eq!(t.fields[2].column_width(), 8);
}

/// Номера 180–182 заняты командами записей `tvision::mvc`: их не
/// предлагают для новых команд, а по имени они известны модели.
#[test]
fn record_commands_are_reserved() {
    let mut app = AppModel::starter("x");
    for v in 101..180u16 {
        app.commands.push(CommandDef { name: format!("C{v}"), value: v, action: Action::None, comment: String::new() });
    }
    assert_eq!(app.next_command_value(), 183);
    assert_eq!(app.command_value("mvc::CM_RECORD_ADD"), Some(180));
    assert_eq!(app.command_expr("mvc::CM_RECORD_DELETE"), "mvc::CM_RECORD_DELETE");
}

#[test]
fn data_table_checks() {
    let t = goods_table();
    assert!(t.check(&[]).is_empty(), "{:?}", t.check(&[]));
    let mut bad = goods_table();
    bad.name = "1goods".into();
    bad.file = "data/goods.csv".into();
    bad.editor = DataEditor::Form("nope".into());
    bad.fields[1].name = "name".into();
    bad.fields[2].name = "id".into();
    bad.fields[3].title = "~~".into();
    bad.fields[4].kind = DataKind::Choice(vec![]);
    bad.fields[0].check = "range:a..b".into();
    let w = bad.check(&[]).join("\n");
    for part in
        ["идентификатор", ".csv", "нет формы правки «nope»", "«name» повторяется", "занято ключом", "пустая подпись", "нет пунктов", "проверка"]
    {
        assert!(w.contains(part), "нет «{part}» в:\n{w}");
    }
    // Форма правки должна быть диалогом.
    let mut win = Form::new("good_edit", "Товар");
    win.class = FormClass::Window;
    let mut t = goods_table();
    t.editor = DataEditor::Form("good_edit".into());
    assert!(t.check(&[win]).join("\n").contains("должна быть диалогом"));
    let mut empty = DataTable::new("empty", "Пусто");
    empty.file = String::new();
    let w = empty.check(&[]).join("\n");
    assert!(w.contains("не задан файл") && w.contains("нет ни одного поля"), "{w}");
}

/// Подключение таблицы к каркасу: команда, «Справочники», клавиши записей.
#[test]
fn add_table_ui_adds_command_menu_and_status() {
    let mut app = AppModel::starter("Склад");
    let t = DataTable::new("goods", "Товары");
    let name = app.add_table_ui(&t);
    assert_eq!(name, "OPEN_GOODS");
    let c = app.commands.iter().find(|c| c.name == name).unwrap();
    assert_eq!(c.action, Action::Table("goods".into()));
    assert!(!BUILTIN_COMMANDS.iter().any(|(_, v, _)| *v == c.value));
    let titles: Vec<String> = app.menu.iter().map(|m| if let MenuNode::Sub { title, .. } = m { title.clone() } else { String::new() }).collect();
    assert_eq!(titles, vec!["~Ф~айл", "~С~правочники", "~О~кно"]);
    let MenuNode::Sub { children, .. } = &app.menu[1] else { panic!() };
    assert!(matches!(&children[0], MenuNode::Item { title, command, .. } if title == "~Т~овары" && command == "OPEN_GOODS"));
    let keys: Vec<&str> = app.status.iter().map(|e| e.command.as_str()).collect();
    assert!(keys.ends_with(&["mvc::CM_RECORD_ADD", "mvc::CM_RECORD_EDIT", "mvc::CM_RECORD_DELETE"]), "{keys:?}");
    // Второй раз ничего не повторяется; вторая таблица — своя буква.
    let before = app.clone();
    assert_eq!(app.add_table_ui(&t), "OPEN_GOODS");
    assert_eq!(app, before);
    app.add_table_ui(&DataTable::new("suppliers", "Товарищества"));
    let MenuNode::Sub { children, .. } = &app.menu[1] else { panic!() };
    assert!(matches!(&children[1], MenuNode::Item { title, .. } if title == "Т~о~варищества"), "{children:?}");
    assert_eq!(app.status.len(), before.status.len());
}

/// Своя команда `GOODS` («ваш код») с пунктом меню становится командой
/// таблицы `goods`: без второй команды и второго пункта.
#[test]
fn add_table_ui_reuses_own_command() {
    let mut app = AppModel::starter("Склад");
    let value = app.next_command_value();
    app.commands.push(CommandDef { name: "GOODS".into(), value, action: Action::None, comment: String::new() });
    let item = MenuNode::Item { title: "~Т~овары".into(), command: "GOODS".into(), key: "F3".into(), help: 0 };
    app.menu.insert(1, MenuNode::Sub { title: "~С~клад".into(), key: String::new(), help: 0, children: vec![item] });
    let commands = app.commands.len();
    assert_eq!(app.add_table_ui(&DataTable::new("goods", "Товары")), "GOODS");
    assert_eq!(app.commands.len(), commands);
    assert_eq!(app.commands.last().unwrap().action, Action::Table("goods".into()));
    let MenuNode::Sub { children, .. } = &app.menu[1] else { panic!() };
    assert_eq!(children.len(), 1);
    // «Справочники» не создаётся: пункт уже есть; клавиши записей есть.
    assert_eq!(app.menu.len(), 3);
    assert!(app.status.iter().any(|e| e.command == "mvc::CM_RECORD_ADD"));
}

/// Удаление таблицы убирает всё, что добавило подключение.
#[test]
fn remove_table_ui_undoes_add_table_ui() {
    let start = AppModel::starter("Склад");
    let mut app = start.clone();
    app.add_table_ui(&DataTable::new("goods", "Товары"));
    app.add_table_ui(&DataTable::new("firms", "Поставщики"));
    app.remove_table_ui("goods", false);
    assert!(app.commands.iter().any(|c| c.name == "OPEN_FIRMS"));
    assert!(app.status.iter().any(|e| e.command == "mvc::CM_RECORD_ADD"), "другие таблицы остались — клавиши тоже");
    app.remove_table_ui("firms", true);
    assert_eq!(app, start);
}

/// Форма правки по таблице: элемент по виду поля, метки со связями, OK и
/// «Отмена»; проверка формы её принимает и видит расхождения.
#[test]
fn edit_form_matches_table_and_checks() {
    let t = goods_table();
    let f = t.edit_form();
    assert_eq!(f.name, "goods_edit");
    assert_eq!(f.class, FormClass::Dialog);
    assert!(f.check().is_empty(), "{:?}", f.check());
    let kind = |n: &str| f.controls.iter().find(|c| c.name == n).map(|c| c.kind);
    assert_eq!(
        ["name", "sku", "qty", "price", "unit", "order", "since"].map(kind),
        [Kind::InputLine, Kind::InputLine, Kind::InputLine, Kind::InputLine, Kind::RadioButtons, Kind::CheckBoxes, Kind::DatePicker].map(Some)
    );
    let ctl = |n: &str| f.controls.iter().find(|c| c.name == n).unwrap().clone();
    assert_eq!(ctl("sku").validator, "picture:###-####");
    assert_eq!(ctl("qty").validator, "filter:-0123456789");
    assert_eq!(ctl("name").max_len, 80);
    assert_eq!(ctl("unit").items, vec!["шт", "кг", "л"]);
    assert_eq!(ctl("lbl_name").link, "name");
    assert!(f.controls.iter().any(|c| c.kind == Kind::Button && c.command == "cm::CANCEL"));
    assert!(t.check_form(&f).is_empty(), "{:?}", t.check_form(&f));
    // Много вариантов — поле со списком.
    let mut many = t.clone();
    many.fields[4].kind = DataKind::Choice((1..=6).map(|i| i.to_string()).collect());
    assert_eq!(many.edit_form().controls.iter().find(|c| c.name == "unit").unwrap().kind, Kind::ComboBox);
    // Расхождения: нет поля, не тот элемент, лишний элемент, нет OK.
    let mut g = f.clone();
    g.controls.retain(|c| c.name != "price" && c.name != "ok");
    g.controls.iter_mut().find(|c| c.name == "order").unwrap().kind = Kind::InputLine;
    g.controls.push(Control::new(Kind::InputLine, "note", 2, 2));
    let w = t.check_form(&g).join("\n");
    for part in ["нет элемента для поля «price»", "поле «order» (да/нет) нельзя править", "элемент «note» не связан", "нет кнопки с командой cm::OK"]
    {
        assert!(w.contains(part), "нет «{part}» в:\n{w}");
    }
    // Через check() таблицы с editor: form:… — те же замечания.
    let mut tf = t.clone();
    tf.editor = DataEditor::Form("goods_edit".into());
    assert!(tf.check(&[g]).iter().any(|x| x.contains("price")));
}
