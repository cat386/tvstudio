//! Сочетания клавиш: разбор записи (`Ctrl+N`), каноническое имя и
//! выражение Rust, которое создаёт сочетание.

use tvision::{Key, KeyEvent, Mods};

/// Разбор сочетания клавиш: `F2`, `Alt+X`, `Ctrl+N`, `Shift+F6`,
/// `Ctrl+Ins`, `Shift+Del`. Разделитель — `+` или `-`.
pub fn parse_key(s: &str) -> Option<KeyEvent> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let parts: Vec<&str> = s.split(['+', '-']).filter(|p| !p.is_empty()).collect();
    let (last, mods_part) = parts.split_last()?;
    let mut mods = Mods::NONE;
    for m in mods_part {
        match m.to_lowercase().as_str() {
            "ctrl" | "ctl" | "control" => mods.ctrl = true,
            "alt" => mods.alt = true,
            "shift" => mods.shift = true,
            _ => return None,
        }
    }
    let l = last.to_lowercase();
    let key = match l.as_str() {
        "enter" => Key::Enter,
        "esc" | "escape" => Key::Esc,
        "tab" => Key::Tab,
        "backspace" | "bksp" => Key::Backspace,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pgup" | "pageup" => Key::PgUp,
        "pgdn" | "pagedown" => Key::PgDn,
        "ins" | "insert" => Key::Ins,
        "del" | "delete" => Key::Del,
        "space" => Key::Char(' '),
        _ if l.len() >= 2 && l.starts_with('f') && l[1..].chars().all(|c| c.is_ascii_digit()) => {
            let n: u8 = l[1..].parse().ok()?;
            if !(1..=12).contains(&n) {
                return None;
            }
            Key::F(n)
        }
        _ if last.chars().count() == 1 => Key::Char(last.chars().next()?.to_ascii_uppercase()),
        _ => return None,
    };
    Some(KeyEvent::new(key, mods))
}

/// Выражение Rust, создающее сочетание клавиш.
pub fn key_expr(k: &KeyEvent) -> String {
    let key = match k.key {
        Key::Char(c) => format!("Key::Char({:?})", c),
        Key::F(n) => format!("Key::F({})", n),
        other => format!("Key::{:?}", other),
    };
    let m = k.mods;
    let mods = match (m.shift, m.ctrl, m.alt) {
        (false, false, false) => "Mods::NONE".to_string(),
        (true, false, false) => "Mods::SHIFT".to_string(),
        (false, true, false) => "Mods::CTRL".to_string(),
        (false, false, true) => "Mods::ALT".to_string(),
        (true, true, false) => "Mods::CTRL_SHIFT".to_string(),
        (s, c, a) => format!("Mods {{ shift: {}, ctrl: {}, alt: {} }}", s, c, a),
    };
    format!("KeyEvent::new({}, {})", key, mods)
}

/// Текст клавиши для модели: подпись из программы, если она означает ту
/// же клавишу (сохраняем «Alt-X» как было), иначе — каноническая запись.
pub(crate) fn key_text(k: &KeyEvent, param: &str) -> String {
    if let Some(p) = parse_key(param) {
        if p == *k || (matches!((p.key, k.key), (Key::Char(a), Key::Char(b)) if a.eq_ignore_ascii_case(&b)) && p.mods == k.mods) {
            return param.trim().to_string();
        }
    }
    key_name(k)
}

/// Каноническое имя клавиши, понятное `parse_key`.
pub fn key_name(k: &KeyEvent) -> String {
    let mut s = String::new();
    let mut shift = k.mods.shift;
    if k.mods.ctrl {
        s.push_str("Ctrl+");
    }
    if k.mods.alt {
        s.push_str("Alt+");
    }
    let name = match k.key {
        Key::Char(' ') => "Space".to_string(),
        Key::Char(c) => c.to_uppercase().to_string(),
        Key::F(n) => format!("F{}", n),
        Key::BackTab => {
            shift = true;
            "Tab".into()
        }
        Key::PgUp => "PgUp".into(),
        Key::PgDn => "PgDn".into(),
        other => format!("{:?}", other),
    };
    if shift {
        s.push_str("Shift+");
    }
    s.push_str(&name);
    s
}
