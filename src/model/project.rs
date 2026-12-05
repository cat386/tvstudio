//! Проект: зависимость tvision-rs, вид проекта, файл `*.tvsp` и формы.

use std::path::{Path, PathBuf};

use crate::json::Json;

use super::{about_form, cargo_layout, cargo_package_name, cargo_path, is_crate_name, AppModel, BuildOptions, DataTable};

/// Откуда брать tvision-rs в новом проекте.
#[derive(Clone, Debug, PartialEq)]
pub enum Dependency {
    /// Локальный путь (относительный — от каталога проекта).
    Path(String),
    /// Репозиторий git.
    Git(String),
}

impl Dependency {
    /// Определить вид зависимости по строке: ссылка (`https://…`,
    /// `git@…`, `ssh://…`) — git, иначе — путь на диске. Пустая строка — `None`.
    pub fn detect(s: &str) -> Option<Dependency> {
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        if s.contains("://") || s.starts_with("git@") {
            Some(Dependency::Git(s.to_string()))
        } else {
            Some(Dependency::Path(s.to_string()))
        }
    }

    pub fn cargo_line(&self) -> String {
        match self {
            Dependency::Path(p) => format!("tvision-rs = {{ path = \"{}\" }}", cargo_path(p)),
            Dependency::Git(u) => format!("tvision-rs = {{ git = \"{}\" }}", u),
        }
    }
}

/// Тип проекта.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ProjectKind {
    /// Приложение на tvision-rs: формы, модель меню и команд, генерация кода.
    #[default]
    Tvision,
    /// Обычная программа на Rust: только код, без форм и модели.
    Rust,
}

impl ProjectKind {
    pub const ALL: [ProjectKind; 2] = [ProjectKind::Tvision, ProjectKind::Rust];

    /// Надпись в диалоге «Новый проект».
    pub fn title(self) -> &'static str {
        match self {
            ProjectKind::Tvision => "Приложение с формами (tvision-rs)",
            ProjectKind::Rust => "Обычная программа Rust",
        }
    }

    /// Значение поля `kind` в файле проекта.
    pub fn tag(self) -> &'static str {
        match self {
            ProjectKind::Tvision => "tvision",
            ProjectKind::Rust => "rust",
        }
    }

    /// Разбор поля `kind`; нет поля (старые проекты) — tvision-rs.
    pub fn from_tag(s: &str) -> ProjectKind {
        if s == "rust" {
            ProjectKind::Rust
        } else {
            ProjectKind::Tvision
        }
    }
}

/// Проект TV Studio.
#[derive(Clone, Debug)]
pub struct Project {
    /// Каталог проекта (там же `Cargo.toml`).
    pub dir: PathBuf,
    /// Имя проекта = имя пакета Cargo.
    pub name: String,
    /// Тип: приложение tvision-rs или обычная программа на Rust.
    pub kind: ProjectKind,
    pub app: AppModel,
    /// Имена форм (файлы `forms/<имя>.tvf`).
    pub forms: Vec<String>,
    /// Файлы, открытые в редакторе при прошлом сохранении (относительные пути).
    pub open_files: Vec<String>,
    /// Параметры сборки (профиль, features, платформа…).
    pub build: BuildOptions,
    /// Точки останова: (путь от каталога проекта через «/», строка с 1).
    pub breakpoints: Vec<(String, usize)>,
    /// Таблицы данных (раздел `data`).
    pub data: Vec<DataTable>,
}

/// Расширение файла проекта.
pub const PROJECT_EXT: &str = "tvsp";
/// Расширение файла формы.
pub const FORM_EXT: &str = "tvf";

impl Project {
    /// Путь к файлу проекта.
    pub fn file(&self) -> PathBuf {
        self.dir.join(format!("{}.{}", self.name, PROJECT_EXT))
    }

    /// Есть ли у проекта формы и модель приложения (проект tvision-rs).
    pub fn has_forms(&self) -> bool {
        self.kind == ProjectKind::Tvision
    }

    /// Путь к файлу формы.
    pub fn form_path(&self, form: &str) -> PathBuf {
        self.dir.join("forms").join(format!("{}.{}", form, FORM_EXT))
    }

    /// Путь к сгенерированному модулю формы.
    pub fn form_code_path(&self, form: &str) -> PathBuf {
        self.dir.join("src").join("forms").join(format!("{}.rs", form))
    }

    /// Путь относительно каталога проекта (для заголовков и сообщений).
    pub fn rel(&self, p: &Path) -> String {
        p.strip_prefix(&self.dir).unwrap_or(p).display().to_string().replace('\\', "/")
    }

    pub fn to_json(&self) -> Json {
        let mut j = Json::obj(vec![
            ("format", Json::s("tvstudio-project")),
            ("version", Json::i(1)),
            ("name", Json::s(&self.name)),
            ("kind", Json::s(self.kind.tag())),
            ("forms", Json::from_strings(&self.forms)),
            ("open_files", Json::from_strings(&self.open_files)),
            ("app", self.app.to_json()),
        ]);
        if let Json::Obj(v) = &mut j {
            if !self.build.is_default() {
                v.push(("build".into(), self.build.to_json()));
            }
            if !self.breakpoints.is_empty() {
                let list: Vec<String> = self.breakpoints.iter().map(|(f, l)| format!("{f}:{l}")).collect();
                v.push(("breakpoints".into(), Json::from_strings(&list)));
            }
            if !self.data.is_empty() {
                v.push(("data".into(), Json::Arr(self.data.iter().map(DataTable::to_json).collect())));
            }
        }
        j
    }

    /// Загрузить проект из файла `*.tvsp` (YAML; файлы старых версий — TOML или JSON).
    pub fn load(path: &Path) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| format!("{}: {}", path.display(), e))?;
        let j = crate::yaml::parse_document(&s).map_err(|e| format!("{}: {}", path.display(), e))?;
        if j.str("format") != "tvstudio-project" {
            return Err(format!("{}: это не файл проекта TV Studio", path.display()));
        }
        let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let dir = if dir.as_os_str().is_empty() { PathBuf::from(".") } else { dir };
        let dir = tvision::widgets::editor::absolute(&dir);
        Ok(Project {
            dir,
            name: j.str("name"),
            kind: ProjectKind::from_tag(&j.str("kind")),
            app: AppModel::from_json(j.get("app").unwrap_or(&Json::Null)),
            forms: j.strings("forms"),
            open_files: j.strings("open_files"),
            build: BuildOptions::from_json(j.get("build").unwrap_or(&Json::Null)),
            breakpoints: j
                .strings("breakpoints")
                .iter()
                .filter_map(|b| b.rsplit_once(':').and_then(|(f, l)| Some((f.to_string(), l.parse().ok().filter(|l| *l > 0)?))))
                .collect(),
            data: j.arr("data").iter().map(DataTable::from_json).collect(),
        })
    }

    /// Сохранить файл проекта в YAML.
    pub fn save(&self) -> Result<(), String> {
        let p = self.file();
        let text = crate::yaml::to_string(&self.to_json());
        crate::fileio::write_atomic(&p, &text).map_err(|e| format!("{}: {}", p.display(), e))
    }

    /// Каталог нового проекта `parent/name` (имя и отсутствие проекта проверены).
    fn new_dir(parent: &Path, name: &str) -> Result<PathBuf, String> {
        if !is_crate_name(name) {
            return Err(format!("«{}» не годится как имя пакета (латинские буквы, цифры, _ и -)", name));
        }
        let dir = tvision::widgets::editor::absolute(&parent.join(name));
        if dir.join("Cargo.toml").exists() {
            return Err(format!("в каталоге {} уже есть проект Cargo", dir.display()));
        }
        Ok(dir)
    }

    /// Создать проект — обычную программу на Rust: каталог, `Cargo.toml`
    /// без зависимостей, `src/main.rs` и файл проекта. Ни форм, ни модели.
    pub fn create_rust(parent: &Path, name: &str) -> Result<Self, String> {
        let dir = Self::new_dir(parent, name)?;
        let src = dir.join("src");
        std::fs::create_dir_all(&src).map_err(|e| format!("{}: {}", src.display(), e))?;
        let write = |p: PathBuf, s: String| std::fs::write(&p, s).map_err(|e| format!("{}: {}", p.display(), e));
        write(dir.join("Cargo.toml"), format!("[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n", name))?;
        write(dir.join(".gitignore"), "/target\n".into())?;
        write(src.join("main.rs"), "fn main() {\n    println!(\"Hello, world!\");\n}\n".into())?;
        let p = Project {
            dir,
            name: name.into(),
            kind: ProjectKind::Rust,
            app: AppModel::starter(name),
            forms: vec![],
            open_files: vec!["src/main.rs".into()],
            build: BuildOptions::default(),
            breakpoints: Vec::new(),
            data: Vec::new(),
        };
        p.save()?;
        Ok(p)
    }

    /// Взять в проект готовые исходники на Rust: каталог `dir` с `Cargo.toml`.
    /// Рядом с `Cargo.toml` создаётся файл проекта типа «программа на Rust»
    /// (имя — из `[package] name`, иначе имя каталога); исходники не
    /// трогаются. Открыты будут `src/main.rs` или `src/lib.rs`.
    pub fn adopt_rust(dir: &Path) -> Result<Self, String> {
        let dir = tvision::widgets::editor::absolute(dir);
        let cargo = dir.join("Cargo.toml");
        let text = std::fs::read_to_string(&cargo).map_err(|_| format!("в каталоге {} нет Cargo.toml — это не исходники Rust", dir.display()))?;
        let name = cargo_package_name(&text)
            .or_else(|| dir.file_name().map(|n| n.to_string_lossy().to_string()))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "project".into());
        // Открыть main.rs / lib.rs корневого пакета, а у workspace без
        // своего пакета — первого участника, где он есть.
        let layout = cargo_layout(&dir);
        let roots = std::iter::once(dir.clone()).chain(layout.members.iter().map(|m| m.dir.clone()));
        let open_files = roots
            .flat_map(|d| ["src/main.rs", "src/lib.rs"].map(|f| d.join(f)))
            .find(|f| f.is_file())
            .and_then(|f| f.strip_prefix(&dir).ok().map(|r| r.to_string_lossy().replace('\\', "/")))
            .map(|f| vec![f])
            .unwrap_or_default();
        let p = Project {
            dir,
            name: name.clone(),
            kind: ProjectKind::Rust,
            app: AppModel::starter(&name),
            forms: vec![],
            open_files,
            build: BuildOptions::default(),
            breakpoints: Vec::new(),
            data: Vec::new(),
        };
        if p.file().exists() {
            return Err(format!("файл проекта {} уже есть", p.file().display()));
        }
        p.save()?;
        Ok(p)
    }

    /// Создать новый проект tvision-rs: каталог, `Cargo.toml`, `src/main.rs`,
    /// файл проекта и форму «О программе».
    pub fn create(parent: &Path, name: &str, dep: &Dependency) -> Result<Self, String> {
        let dir = Self::new_dir(parent, name)?;
        if let Dependency::Path(p) = dep {
            // Относительный путь считается от каталога проекта (как в Cargo).
            let lib = normalize(&if Path::new(p).is_absolute() { PathBuf::from(p) } else { dir.join(p) });
            if !lib.join("Cargo.toml").exists() {
                return Err(format!(
                    "по пути «{}» нет tvision-rs (не найден {}).\nУкажите каталог библиотеки или ссылку git https://github.com/cat386/tvision-rs",
                    p,
                    lib.join("Cargo.toml").display()
                ));
            }
        }
        let mk = |p: &Path| std::fs::create_dir_all(p).map_err(|e| format!("{}: {}", p.display(), e));
        mk(&dir.join("src").join("forms"))?;
        mk(&dir.join("forms"))?;
        let write = |p: PathBuf, s: String| std::fs::write(&p, s).map_err(|e| format!("{}: {}", p.display(), e));
        write(
            dir.join("Cargo.toml"),
            format!("[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n{}\n", name, dep.cargo_line()),
        )?;
        write(dir.join(".gitignore"), "/target\n".into())?;
        let title = name.to_string();
        let p = Project {
            dir: dir.clone(),
            name: name.into(),
            kind: ProjectKind::Tvision,
            app: AppModel::starter(&title),
            forms: vec!["about".into()],
            open_files: vec![],
            build: BuildOptions::default(),
            breakpoints: Vec::new(),
            data: Vec::new(),
        };
        write(dir.join("src").join("main.rs"), crate::codegen::main_rs(&p))?;
        about_form(&title).save(&p.form_path("about"))?;
        p.save()?;
        Ok(p)
    }
}

/// Убрать из пути `.` и `..` без обращения к диску (каталога проекта
/// ещё нет, и ОС не раскрыла бы `..` через него).
pub fn normalize(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}
