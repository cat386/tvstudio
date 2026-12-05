//! Лексер исходников Rust для импорта программ и извлечения форм:
//! идентификаторы, строки, символы, числа и знаки препинания с байтовыми
//! смещениями. Комментарии пропускаются. Это не компилятор: понимается
//! ровно то, что нужно для разбора меню, строки состояния и диалогов.

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Tk {
    Id(String),
    Str(String),
    Chr(char),
    Num(String),
    P(char),
}

#[derive(Clone, Debug)]
pub(crate) struct Tok {
    pub(crate) t: Tk,
    /// Байтовые смещения в исходнике.
    pub(crate) s: usize,
    pub(crate) e: usize,
}

pub(crate) fn lex(src: &str) -> Vec<Tok> {
    let b: Vec<(usize, char)> = src.char_indices().collect();
    let n = b.len();
    let end_of = |i: usize| if i < n { b[i].0 } else { src.len() };
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let (pos, c) = b[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        // Комментарии.
        if c == '/' && i + 1 < n && b[i + 1].1 == '/' {
            while i < n && b[i].1 != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < n && b[i + 1].1 == '*' {
            let mut depth = 0;
            while i < n {
                if b[i].1 == '/' && i + 1 < n && b[i + 1].1 == '*' {
                    depth += 1;
                    i += 2;
                } else if b[i].1 == '*' && i + 1 < n && b[i + 1].1 == '/' {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // Сырые и байтовые строки: r"…", r#"…"#, b"…", br"…".
        if (c == 'r' || c == 'b') && i + 1 < n {
            let mut j = i + 1;
            if c == 'b' && j < n && b[j].1 == 'r' {
                j += 1;
            }
            let raw = c == 'r' || (j > i + 1);
            let mut hashes = 0;
            while raw && j < n && b[j].1 == '#' {
                hashes += 1;
                j += 1;
            }
            if j < n && b[j].1 == '"' && (raw || c == 'b') {
                if raw {
                    let start = j + 1;
                    let mut k = start;
                    loop {
                        if k >= n {
                            break;
                        }
                        if b[k].1 == '"' && (0..hashes).all(|h| k + 1 + h < n && b[k + 1 + h].1 == '#') {
                            break;
                        }
                        k += 1;
                    }
                    let text: String = b[start..k.min(n)].iter().map(|x| x.1).collect();
                    let e = (k + 1 + hashes).min(n);
                    out.push(Tok { t: Tk::Str(text), s: pos, e: end_of(e) });
                    i = e;
                    continue;
                }
                // b"…" — как обычная строка, со смещением на «b».
                i = j;
                let (text, e) = lex_str(&b, i);
                out.push(Tok { t: Tk::Str(text), s: pos, e: end_of(e) });
                i = e;
                continue;
            }
        }
        if c.is_alphabetic() || c == '_' {
            let mut j = i;
            while j < n && (b[j].1.is_alphanumeric() || b[j].1 == '_') {
                j += 1;
            }
            let w: String = b[i..j].iter().map(|x| x.1).collect();
            out.push(Tok { t: Tk::Id(w), s: pos, e: end_of(j) });
            i = j;
            continue;
        }
        if c.is_ascii_digit() {
            let mut j = i;
            while j < n && (b[j].1.is_ascii_alphanumeric() || b[j].1 == '_' || (b[j].1 == '.' && j + 1 < n && b[j + 1].1.is_ascii_digit())) {
                j += 1;
            }
            let w: String = b[i..j].iter().map(|x| x.1).collect();
            out.push(Tok { t: Tk::Num(w), s: pos, e: end_of(j) });
            i = j;
            continue;
        }
        if c == '"' {
            let (text, e) = lex_str(&b, i);
            out.push(Tok { t: Tk::Str(text), s: pos, e: end_of(e) });
            i = e;
            continue;
        }
        if c == '\'' {
            // Символ 'x', '\n', '\u{..}' — или время жизни 'a.
            if i + 1 < n && b[i + 1].1 == '\\' {
                let mut k = i + 2;
                while k < n && b[k].1 != '\'' {
                    k += 1;
                }
                let esc: String = b[i + 1..k.min(n)].iter().map(|x| x.1).collect();
                out.push(Tok { t: Tk::Chr(unescape_char(&esc)), s: pos, e: end_of(k + 1) });
                i = k + 1;
                continue;
            }
            if i + 2 < n && b[i + 2].1 == '\'' {
                out.push(Tok { t: Tk::Chr(b[i + 1].1), s: pos, e: end_of(i + 3) });
                i += 3;
                continue;
            }
            out.push(Tok { t: Tk::P('\''), s: pos, e: end_of(i + 1) });
            i += 1;
            continue;
        }
        out.push(Tok { t: Tk::P(c), s: pos, e: end_of(i + 1) });
        i += 1;
    }
    out
}

/// Обычная строка с `"` в позиции `i`. Возвращает текст и индекс за ней.
fn lex_str(b: &[(usize, char)], i: usize) -> (String, usize) {
    let n = b.len();
    let mut k = i + 1;
    let mut s = String::new();
    while k < n && b[k].1 != '"' {
        if b[k].1 == '\\' && k + 1 < n {
            let e = b[k + 1].1;
            k += 2;
            match e {
                'n' => s.push('\n'),
                't' => s.push('\t'),
                'r' => s.push('\r'),
                '0' => s.push('\0'),
                '\\' => s.push('\\'),
                '"' => s.push('"'),
                '\'' => s.push('\''),
                'x' => {
                    let h: String = b[k..(k + 2).min(n)].iter().map(|x| x.1).collect();
                    k += 2;
                    s.push(u32::from_str_radix(&h, 16).ok().and_then(char::from_u32).unwrap_or('?'));
                }
                'u' => {
                    // \u{XXXX}
                    let mut h = String::new();
                    if k < n && b[k].1 == '{' {
                        k += 1;
                        while k < n && b[k].1 != '}' {
                            h.push(b[k].1);
                            k += 1;
                        }
                        k += 1;
                    }
                    s.push(u32::from_str_radix(&h, 16).ok().and_then(char::from_u32).unwrap_or('?'));
                }
                '\n' => {
                    // Перенос строки внутри литерала: пропускаем отступ.
                    while k < n && b[k].1.is_whitespace() {
                        k += 1;
                    }
                }
                other => s.push(other),
            }
            continue;
        }
        s.push(b[k].1);
        k += 1;
    }
    (s, (k + 1).min(n))
}

fn unescape_char(esc: &str) -> char {
    let mut it = esc.chars();
    it.next(); // '\\'
    match it.next() {
        Some('n') => '\n',
        Some('t') => '\t',
        Some('r') => '\r',
        Some('0') => '\0',
        Some('x') => u32::from_str_radix(&it.collect::<String>(), 16).ok().and_then(char::from_u32).unwrap_or('?'),
        Some('u') => {
            let h: String = it.filter(|c| c.is_ascii_hexdigit()).collect();
            u32::from_str_radix(&h, 16).ok().and_then(char::from_u32).unwrap_or('?')
        }
        Some(c) => c,
        None => '\\',
    }
}

pub(crate) fn parse_int(s: &str) -> Option<i64> {
    let mut t: String = s.chars().filter(|&c| c != '_').collect();
    // Суффиксы типа: 100u16, 5i64.
    for suf in ["usize", "isize", "u8", "u16", "u32", "u64", "i8", "i16", "i32", "i64"] {
        if let Some(x) = t.strip_suffix(suf) {
            t = x.to_string();
            break;
        }
    }
    if let Some(h) = t.strip_prefix("0x") {
        i64::from_str_radix(h, 16).ok()
    } else {
        t.parse().ok()
    }
}
