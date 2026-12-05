#!/usr/bin/env python3
"""Руководство docs/guide.md → книга docs/guide.pdf.

    python docs/tools/build_pdf.py [выходной.pdf] [--no-shots]

Нужны: Python 3 с пакетами markdown, pygments, pypdf, fonttools,
playwright (и браузер Chromium для playwright), Rust (cargo) и соседний
каталог ../tvision-rs — его берут проекты, которые собирает съёмка.

Сначала заново снимаются экраны docs/screens/*.svg: тест
`cargo test --test screenshots -- --ignored` запускает TV Studio на
невидимом терминале и сохраняет `Program::screen()` через
`ScreenBuffer::to_svg`. `--no-shots` — взять готовые снимки.

Как устроено: Markdown → один HTML (вёрстка для печати — style.css) →
PDF через Chromium. Главы (`##`) делятся на части: «Работа в студии»,
«Учебный проект „Склад“» и «Приложение» (шпаргалка и указатель).
Номера страниц в оглавлении и указателе ставятся вторым проходом: с
обложки на каждый заголовок и на каждое место из указателя ведёт
невидимая ссылка, поэтому Chromium создаёт для него именованное
назначение, и по нему видно, на какой странице оно оказалось.

Колонтитулы (часть и глава сверху, номер страницы снизу) Chromium по
главам менять не умеет, поэтому они рисуются отдельным PDF и
накладываются на готовые страницы (как и обложка). Закладки — pypdf.
"""

import datetime
import html
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

import markdown

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fonts import font_css  # noqa: E402
from pypdf import PdfReader, PdfWriter  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
DOCS = os.path.normpath(os.path.join(HERE, ".."))
ROOT = os.path.normpath(os.path.join(DOCS, ".."))
SRC = os.path.join(DOCS, "guide.md")
REPO_URL = "https://github.com/cat386/tvstudio"
TITLE = "TV Studio — руководство пользователя"

SCREEN_COLS = 100  # снимок шириной 100 клеток — во всю ширину текста

# Части книги: заголовок первой главы части → (номер, название, подпись).
PARTS = {
    "Запуск и тестовый проект": ("Часть 1", "Работа в студии",
                                 "Запуск, меню, повседневные сценарии, редактор и LSP, сборка, Git, настройки."),
    "Что строим": ("Часть 2", "Учебный проект «Склад»",
                   "Восемь шагов: модель приложения, формы, сложные компоненты, таблицы данных, код, сборка."),
    "Шпаргалка и чек-лист": ("Приложение", "Шпаргалка и указатель",
                             "Клавиши, чек-листы новой формы и таблицы данных, указатель команд меню и клавиш."),
}
PART_HEADS = {"Часть 1": "Часть 1. Работа в студии", "Часть 2": "Часть 2. Учебный проект «Склад»",
              "Приложение": "Приложение"}


def slug(text):
    """Якорь как у GitHub: строчные, без знаков, пробелы → дефисы."""
    t = re.sub(r"<[^>]+>", "", text)
    t = html.unescape(t).strip().lower()
    t = re.sub(r"[^\w\- ]", "", t)
    return t.replace(" ", "-")


# ----------------------------------------------------------------------
# Рисунки
# ----------------------------------------------------------------------

def svg_inline(name):
    """SVG снимка без размеров (ширину задаёт вёрстка) и его ширина в клетках."""
    with open(os.path.join(DOCS, name), encoding="utf-8") as f:
        svg = f.read()
    cols = float(re.search(r'viewBox="0 0 ([\d.]+)', svg).group(1)) / 9
    return re.sub(r'(<svg[^>]*?) width="[^"]*" height="[^"]*"', r"\1", svg, count=1), cols


def figure(m, counter):
    """<p><img …></p> + <p><em>Рис. N. …</em></p> → рисунок со снимком
    (SVG остаётся векторным, буквы — текстом) и подписью. Номер — сквозной
    по книге."""
    svg, cols = svg_inline(html.unescape(m.group(1)))
    width = min(100.0, cols / SCREEN_COLS * 100)
    counter[0] += 1
    cap = re.sub(r"^Рис\. \d+\.\s*", "", m.group(2))
    return (f'<figure class="shot"><div class="screen" style="width:{width:.1f}%">{svg}</div>'
            f'<figcaption><b>Рис. {counter[0]}.</b> {cap}</figcaption></figure>')


# ----------------------------------------------------------------------
# Markdown → главы
# ----------------------------------------------------------------------

MD = markdown.Markdown(
    extensions=["tables", "fenced_code", "codehilite", "sane_lists"],
    extension_configs={"codehilite": {"guess_lang": False, "css_class": "hl"}},
)


def chapters():
    """guide.md → [(заголовок главы, markdown главы)]. Вступление до первой
    главы (дата, как обновлять снимки) идёт в начало первой."""
    with open(SRC, encoding="utf-8") as f:
        text = f.read()
    text = re.sub(r"(?m)^---\s*$", "", text)
    pre, *rest = re.split(r"(?m)^(?=## )", text)
    pre = re.sub(r"(?m)^# .*\n", "", pre).strip()
    out = []
    for i, ch in enumerate(rest):
        title, _, body = ch.partition("\n")
        if i == 0:
            body = "\n" + pre + "\n\n" + body
        out.append((title[3:].strip(), body))
    return out


def convert(title, text, marks, figs, used):
    """HTML главы: заголовки с якорями GitHub (глава — h1, разделы — h2…),
    рисунки, ссылки внутри книги и на GitHub."""
    MD.reset()
    body = MD.convert("## " + title + "\n" + text)

    def head(m):
        level, inner = int(m.group(1)), m.group(2)
        base = slug(inner)
        anchor, k = base, 1
        while anchor in used:
            anchor, k = f"{base}-{k}", k + 1
        used.add(anchor)
        lvl = level - 1  # ## — глава книги, ### — раздел
        if lvl in (1, 2):
            marks.append((anchor, lvl, re.sub(r"<[^>]+>", "", html.unescape(inner))))
        return f'<h{lvl} id="{anchor}">{inner}</h{lvl}>'

    body = re.sub(r"<h([2-6])>(.*?)</h\1>", head, body)
    body = re.sub(r'<p><img alt="[^"]*" src="(screens/[^"]+\.svg)" ?/?>\s*</p>\s*<p><em>(.*?)</em></p>',
                  lambda m: figure(m, figs), body, flags=re.S)

    def link(m):
        href = html.unescape(m.group(1))
        if href.startswith(("http://", "https://", "mailto:", "#")):
            return f'href="{html.escape(href)}"'
        path, _, frag = href.partition("#")
        full = os.path.normpath(os.path.join("docs", path)).replace("\\", "/")
        return f'href="{REPO_URL}/blob/main/{full}{"#" + frag if frag else ""}"'

    body = re.sub(r'href="([^"]+)"', link, body)
    body = re.sub(r"<table>(\s*<thead>\s*<tr>(?:\s*<th[^>]*>.*?</th>){4,})", r'<table class="wide">\1', body, flags=re.S)

    def pre(m):  # короткие блоки кода не разрываем между страницами
        cls = "keep" if m.group(0).count("\n") <= 60 else "long"
        return m.group(0).replace('<div class="hl">', f'<div class="hl {cls}">', 1)

    return re.sub(r'<div class="hl">.*?</div>', pre, body, flags=re.S)


# ----------------------------------------------------------------------
# Указатель: команды меню (жирные «Меню → Пункт») и клавиши
# ----------------------------------------------------------------------

KEY_NAMES = r"F1[0-2]|F[1-9]|PgUp|PgDn|Space|Enter|Insert|Tab|Del|Esc|Backspace|←|→|↑|↓|[A-Z0-9.]"
KEY = re.compile(rf"(?<![\w+~])(?:(?:Ctrl|Alt|Shift)\+)+(?:{KEY_NAMES})(?![\w])|(?<![\w+~])F(?:1[0-2]|[1-9])(?![\w+])")
SKIP = {"pre", "code", "svg", "a", "h1", "h2", "h3", "h4", "figcaption", "script", "style"}


def mark_index(body, entries):
    """Расставить невидимые якоря у мест из указателя; `entries` —
    [(вид, термин, якорь)]."""
    out, depth, pos = [], [], 0
    for m in re.finditer(r"<(/?)([a-zA-Z][\w-]*)[^>]*?(/?)>", body):
        text = body[pos:m.start()]
        out.append(text if depth else index_text(text, entries))
        closing, tag, empty = m.group(1), m.group(2).lower(), m.group(3)
        if tag == "strong" and not closing and not depth:
            end = body.find("</strong>", m.end())
            inner = html.unescape(re.sub(r"<[^>]+>", "", body[m.end():end]))
            if "→" in inner:
                a = f"ix{len(entries)}"
                entries.append(("menu", re.sub(r"\s+", " ", inner).strip(" .:"), a))
                out.append(f'<a id="{a}"></a>')
        out.append(m.group(0))
        if tag in SKIP and not empty:
            if closing:
                if depth and depth[-1] == tag:
                    depth.pop()
            else:
                depth.append(tag)
        pos = m.end()
    tail = body[pos:]
    out.append(tail if depth else index_text(tail, entries))
    return "".join(out)


def index_text(text, entries):
    def key(m):
        a = f"ix{len(entries)}"
        entries.append(("key", m.group(0), a))
        return f'<a id="{a}"></a>{m.group(0)}'

    return KEY.sub(key, text)


def key_order(k):
    """Клавиши: сначала без модификаторов, F1…F12 по номеру."""
    parts = k.split("+")
    mods = tuple(("Shift", "Ctrl", "Alt").index(p) + 1 for p in parts[:-1])
    name = parts[-1]
    m = re.fullmatch(r"F(\d+)", name)
    return (len(mods), mods, 0 if m else 1, int(m.group(1)) if m else 0, name)


def build_index(entries, pages):
    def block(kind, sort):
        terms = {}
        for k, term, a in entries:
            if k == kind:
                terms.setdefault(term, []).append(a)
        rows, letter = [], None
        for term in sorted(terms, key=sort):
            first = {}
            for a in terms[term]:
                p = pages.get(a)
                if p and p not in first:
                    first[p] = a
            refs = ", ".join(f'<a href="#{a}">{p}</a>' for p, a in sorted(first.items())) or "000"
            if kind == "menu" and term[0].upper() != letter:
                letter = term[0].upper()
                rows.append(f'<div class="ix-letter">{html.escape(letter)}</div>')
            rows.append(f'<div class="ix">{html.escape(term)} <span class="pg">{refs}</span></div>')
        return "\n".join(rows)

    return (f'<section class="chapter index"><h1 id="ukazatel">Указатель</h1>'
            f'<p>Номера страниц — ссылки на места, где команда или клавиша встречается в тексте.</p>'
            f'<h2 id="ukazatel-menu">Команды меню</h2><div class="ix-cols">{block("menu", str.lower)}</div>'
            f'<h2 id="ukazatel-keys">Клавиши</h2><div class="ix-cols">{block("key", key_order)}</div></section>')


# ----------------------------------------------------------------------
# Книга
# ----------------------------------------------------------------------

def part_of(anchor, marks):
    """Часть книги («Часть 1»…), к которой относится заголовок; None — до первой части."""
    no = None
    for a, lvl, title in marks:
        if lvl == 1 and title in PARTS:
            no = PARTS[title][0]
        if lvl == 1 and a == "ukazatel":
            no = "Приложение"
        if a == anchor:
            return no
    return None


def build_html(pages=None):
    """pages: якорь → номер страницы (после первого прохода)."""
    pages = pages or {}
    marks, figs, used, entries = [], [0], set(), []
    sections, part = [], None
    for title, text in chapters():
        if title in PARTS:
            no, name, note = PARTS[title]
            part = no
            sections.append(f'<section class="part"><div class="part-no">{no}</div>'
                            f'<div class="part-title">{html.escape(name)}</div><p>{note}</p></section>')
        body = mark_index(convert(title, text, marks, figs, used), entries)
        sections.append(f'<section class="{"chapter intro" if part is None else "chapter"}">{body}</section>')
    sections.append(build_index(entries, pages))
    marks += [("ukazatel", 1, "Указатель"), ("ukazatel-menu", 2, "Команды меню"), ("ukazatel-keys", 2, "Клавиши")]

    toc = build_toc(marks, pages)
    today = datetime.date.today()
    rev = subprocess.run(["git", "-C", ROOT, "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
    with open(os.path.join(HERE, "style.css"), encoding="utf-8") as f:
        css = f.read()
    targets = [a for a, _, _ in marks] + [a for _, _, a in entries]
    cover_svg, _ = svg_inline("screens/designer.svg")
    cover = f"""
<section class="cover">
  <div class="cover-top">
    <div class="cover-kicker">Среда визуальной разработки на tvision-rs</div>
    <h1 class="cover-title">TV Studio</h1>
    <div class="cover-sub">Руководство пользователя и учебный проект «Склад»</div>
  </div>
  <div class="cover-screen">{cover_svg}</div>
  <div class="dest-links">{"".join(f'<a href="#{a}">.</a>' for a in targets)}</div>
  <div class="cover-bottom">
    <div>Формы в дизайнере · модель меню и команд · таблицы данных · сборка, тесты, отладка, Git и LSP</div>
    <div class="cover-meta">{today.strftime("%d.%m.%Y")} · ревизия {rev} · {REPO_URL.replace("https://", "")}</div>
  </div>
</section>"""
    doc = f"""<!doctype html>
<html lang="ru"><head><meta charset="utf-8">
<title>{TITLE}</title>
<style>{font_css()}
{css}</style></head>
<body>
{cover}
{toc}
{"".join(sections)}
</body></html>"""
    return doc, marks, entries


def build_toc(marks, pages):
    rows, seen = [], set()
    for anchor, level, title in marks:
        p = part_of(anchor, marks)
        if level == 1 and p and p not in seen:
            seen.add(p)
            rows.append(f'<div class="toc-part">{html.escape(PART_HEADS[p])}</div>')
        cls = "toc1" if level == 1 else "toc2"
        rows.append(f'<a class="{cls}" href="#{anchor}"><span class="t">{html.escape(title)}</span>'
                    f'<span class="dots"></span><span class="pg">{pages.get(anchor, "000")}</span></a>')
    return '<section class="toc"><h1 class="toc-title">Содержание</h1>' + "\n".join(rows) + "</section>"


# ----------------------------------------------------------------------
# PDF
# ----------------------------------------------------------------------

def render(html_text, out):
    from playwright.sync_api import sync_playwright

    with tempfile.NamedTemporaryFile("w", suffix=".html", delete=False, encoding="utf-8") as f:
        f.write(html_text)
        path = f.name
    try:
        with sync_playwright() as p:
            b = p.chromium.launch()
            page = b.new_page()
            page.goto(pathlib.Path(path).as_uri())
            page.evaluate("document.fonts.ready")
            page.pdf(path=out, prefer_css_page_size=True, print_background=True, outline=False, tagged=True)
            b.close()
    finally:
        os.unlink(path)


def short_ids(html_text):
    """Длинные (кириллические) якоря → короткие a1, a2…: именованные
    назначения в PDF остаются короткими, просмотрщики не ругаются."""
    ids = {}
    for m in re.finditer(r'id="([^"]+)"', html_text):
        ids.setdefault(m.group(1), f"a{len(ids) + 1}")
    broken = sorted({h for h in re.findall(r'href="#([^"]+)"', html_text) if h not in ids})
    if broken:
        print(f"предупреждение: {len(broken)} ссылок внутри книги ведут в никуда: {broken[:8]}")
    html_text = re.sub(r'id="([^"]+)"', lambda m: f'id="{ids[m.group(1)]}"', html_text)
    return re.sub(r'href="#([^"]+)"', lambda m: f'href="#{ids.get(m.group(1), m.group(1))}"', html_text), ids


def find_pages(pdf, anchors, idmap):
    """Якорь → номер страницы по именованным назначениям PDF."""
    reader = PdfReader(pdf)
    dests = reader.named_destinations
    out = {}
    for a in anchors:
        name = idmap.get(a, "")
        d = dests.get("/" + name) or dests.get(name)
        out[a] = reader.get_destination_page_number(d) + 1 if d is not None else None
    return out


def running_heads(marks, pages, total):
    """Колонтитулы: (часть, глава или None, номер) или None. Обложка и
    страницы частей — без колонтитулов; первая страница главы — только номер."""
    starts = sorted((pages[a], a, t) for a, lvl, t in marks if lvl == 1 and pages.get(a))
    part_pages = {pages[a] - 1 for a, lvl, t in marks if lvl == 1 and t in PARTS and pages.get(a)}
    chapter_first = {p for p, _, _ in starts}
    out = []
    for p in range(1, total + 1):
        if p == 1 or p in part_pages:
            out.append(None)
            continue
        cur = [(a, t) for s, a, t in starts if s <= p]
        if not cur:
            out.append(("TV Studio · Руководство пользователя", "Содержание", p))
            continue
        a, t = cur[-1]
        part = PART_HEADS.get(part_of(a, marks), "TV Studio · Руководство пользователя")
        out.append((part, None if p in chapter_first else t, p))
    return out


def apply_stamps(pdf, marks, pages):
    """Колонтитулы — отдельным PDF поверх страниц книги."""
    total = len(PdfReader(pdf).pages)
    sheets = []
    for h in running_heads(marks, pages, total):
        if h is None:
            sheets.append('<div class="pg"></div>')
            continue
        part, chapter, n = h
        side = "odd" if n % 2 else "even"
        top = (f'<div class="hd {side}"><span>{html.escape(part)}</span><span class="ch">{html.escape(chapter)}</span></div>'
               if chapter else "")
        sheets.append(f'<div class="pg">{top}<div class="ft {side}">{n}</div></div>')
    doc = f"""<!doctype html><html><head><meta charset="utf-8"><style>{font_css()}
@page {{ size: A4; margin: 0; }}
body {{ margin: 0; font-family: "BookSans", "DejaVu Sans", sans-serif; color: #8a8f98; }}
.pg {{ width: 210mm; height: 297mm; position: relative; page-break-after: always; overflow: hidden; }}
.hd {{ position: absolute; top: 9mm; left: 20mm; right: 18mm; display: flex; justify-content: space-between;
      font-size: 7.4pt; letter-spacing: 0.02em; border-bottom: 0.5pt solid #d9dde4; padding-bottom: 1.4mm; }}
.hd.even {{ flex-direction: row-reverse; }}
.hd .ch {{ color: #9a4a07; font-weight: 600; }}
.ft {{ position: absolute; bottom: 9mm; font-size: 8pt; font-weight: 600; color: #6b7280; }}
.ft.odd {{ right: 18mm; }} .ft.even {{ left: 20mm; }}
</style></head><body>{"".join(sheets)}</body></html>"""
    stamp = pdf + ".heads.pdf"
    render(doc, stamp)
    st = PdfReader(stamp)
    w = PdfWriter(clone_from=pdf)
    for i, page in enumerate(w.pages):
        if i < len(st.pages):
            page.merge_page(st.pages[i])
            page.compress_content_streams()  # merge_page оставляет поток несжатым
    with open(pdf, "wb") as f:
        w.write(f)
    os.unlink(stamp)


def add_outline(pdf, marks, pages):
    """Закладки: Содержание, части с главами и разделами."""
    w = PdfWriter(clone_from=pdf)
    pg = lambda a: (pages.get(a) or 1) - 1  # noqa: E731
    w.add_outline_item(title="Содержание", page_number=1)
    parent = chapter = None
    for anchor, level, title in marks:
        if level == 1:
            if title in PARTS:
                no, name, _ = PARTS[title]
                parent = w.add_outline_item(title=PART_HEADS[no], page_number=pg(anchor) - 1)
            elif part_of(anchor, marks) is None:
                parent = None
            chapter = w.add_outline_item(title=title, page_number=pg(anchor), parent=parent)
        elif chapter is not None:
            w.add_outline_item(title=title, page_number=pg(anchor), parent=chapter)
    w.page_mode = "/UseOutlines"
    w.add_metadata({"/Title": TITLE, "/Author": "TV Studio",
                    "/Subject": "Среда визуальной разработки текстовых приложений на tvision-rs"})
    with open(pdf, "wb") as f:
        w.write(f)


def compress(pdf):
    """Сжать потоками объектов (qpdf, если установлен)."""
    if not shutil.which("qpdf"):
        print("qpdf не найден — PDF не сжат потоками объектов")
        return
    tmp = pdf + ".min.pdf"
    r = subprocess.run(["qpdf", "--object-streams=generate", "--compress-streams=y", "--recompress-flate",
                        "--compression-level=9", pdf, tmp])
    if r.returncode in (0, 3) and os.path.exists(tmp):
        os.replace(tmp, pdf)


def make_shots():
    """Снимки экрана из настоящей студии (tests/screenshots.rs)."""
    r = subprocess.run(["cargo", "test", "--quiet", "--test", "screenshots", "--", "--ignored", "--test-threads=1"], cwd=ROOT)
    if r.returncode != 0:
        sys.exit("снимки экрана не сделаны (cargo test --test screenshots -- --ignored)")


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    if "--no-shots" not in sys.argv:
        make_shots()
    out = args[0] if args else os.path.join(DOCS, "guide.pdf")
    tmp = out + ".pass.pdf"
    # Проход 1: где оказались заголовки и места из указателя.
    html1, marks, entries = build_html()
    anchors = [a for a, _, _ in marks] + [a for _, _, a in entries]
    html1, ids1 = short_ids(html1)
    render(html1, tmp)
    pages = find_pages(tmp, anchors, ids1)
    missing = [a for a in anchors if pages.get(a) is None]
    if missing:
        print(f"предупреждение: не найдены страницы {len(missing)} якорей: {missing[:5]}")
    pages = {a: p for a, p in pages.items() if p}
    # Проход 2: с номерами страниц в оглавлении и указателе.
    html2, marks2, entries2 = build_html(pages)
    html2, ids2 = short_ids(html2)
    with open(os.path.join(HERE, "guide.html"), "w", encoding="utf-8") as f:
        f.write(html2)
    render(html2, out)
    anchors2 = [a for a, _, _ in marks2] + [a for _, _, a in entries2]
    pages2 = find_pages(out, anchors2, ids2)
    moved = [a for a in anchors2 if pages.get(a) != pages2.get(a)]
    if moved:
        print(f"предупреждение: сдвинулись {len(moved)} якорей, например {moved[:3]}")
    os.unlink(tmp)
    # Обложку — отдельно, без полей, поверх первой страницы.
    cover_html = re.sub(r'<section class="toc">.*</body>', "</body>", html2, flags=re.S)
    cover_pdf = out + ".cover.pdf"
    render(cover_html, cover_pdf)
    w = PdfWriter(clone_from=out)
    w.pages[0].merge_page(PdfReader(cover_pdf).pages[0])
    with open(out, "wb") as f:
        w.write(f)
    os.unlink(cover_pdf)
    apply_stamps(out, marks2, pages2)
    add_outline(out, marks2, pages2)
    compress(out)
    figs = html2.count('<figure class="shot"')
    print(f"{out}: страниц {len(PdfReader(out).pages)}, заголовков {len(marks2)}, рисунков {figs}, "
          f"мест в указателе {len(entries2)}")


if __name__ == "__main__":
    main()
