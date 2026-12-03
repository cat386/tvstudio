"""Руководство docs/guide.md → docs/guide.pdf.

Markdown переводится в HTML (пакет markdown), страница печатается в PDF
браузером Edge или Chrome в фоновом режиме. Снимки экрана — SVG из
docs/screens (см. docs/tools/screens.py), в PDF они остаются векторными.

    python docs/tools/build_pdf.py
"""

import os
import re
import shutil
import subprocess
import sys

import markdown
from markdown.extensions.toc import TocExtension, slugify_unicode

DOCS = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
SRC = os.path.join(DOCS, "guide.md")
OUT = os.path.join(DOCS, "guide.pdf")
TMP = os.path.join(DOCS, "_guide_print.html")

CSS = """
@page {
  size: A4;
  margin: 16mm 15mm 18mm 15mm;
  @bottom-center { content: counter(page); font: 9pt 'Segoe UI', sans-serif; color: #777; }
}
body { font: 10.5pt/1.45 'Segoe UI', 'DejaVu Sans', sans-serif; color: #1d1d1f; }
h1 { font-size: 21pt; color: #8a3b00; margin: 0 0 6pt; }
h2 { font-size: 15pt; color: #8a3b00; border-bottom: 1.5pt solid #e0a060;
     padding-bottom: 2pt; margin: 20pt 0 8pt; break-after: avoid; }
h2.chapter { break-before: page; }
h3 { font-size: 12pt; color: #333; margin: 14pt 0 5pt; break-after: avoid; }
p, li { orphans: 3; widows: 3; }
a { color: #0b5cad; text-decoration: none; }
code { font: 9pt 'Cascadia Mono', Consolas, monospace; background: #f3efe8;
       padding: 0 2pt; border-radius: 2pt; }
pre { background: #f6f3ee; border: 0.5pt solid #ddd2c2; border-radius: 3pt;
      padding: 6pt 8pt; break-inside: avoid; white-space: pre-wrap; }
pre code { background: none; padding: 0; font-size: 8.5pt; }
table { border-collapse: collapse; width: 100%; margin: 6pt 0 10pt; font-size: 9.5pt;
        break-inside: auto; }
tr { break-inside: avoid; }
th, td { border: 0.5pt solid #cbbfae; padding: 3pt 5pt; vertical-align: top; text-align: left; }
th { background: #f1e6d6; }
figure { margin: 8pt 0 12pt; break-inside: avoid; text-align: center; }
figure img { width: 100%; border: 0.5pt solid #999; border-radius: 2pt; }
figcaption { font-size: 9pt; color: #555; margin-top: 3pt; font-style: italic; }
hr { border: none; border-top: 0.5pt solid #ccc; }
.toc-title { font-size: 15pt; color: #8a3b00; margin-top: 18pt; }
"""


def browser():
    for p in (
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    ):
        if os.path.exists(p):
            return p
    for name in ("msedge", "microsoft-edge", "google-chrome", "chromium", "chrome"):
        p = shutil.which(name)
        if p:
            return p
    sys.exit("Не найден Edge или Chrome для печати в PDF")


def to_html(text):
    md = markdown.Markdown(
        extensions=["fenced_code", "tables", "sane_lists", TocExtension(slugify=slugify_unicode, toc_depth="2")]
    )
    body = md.convert(text)
    # Картинка отдельным абзацем → рисунок с подписью из alt.
    body = re.sub(
        r'<p><img alt="([^"]*)" src="([^"]*)" ?/?></p>',
        r'<figure><img src="\2" alt="\1"><figcaption>\1</figcaption></figure>',
        body,
    )
    # Ссылки на другие .md внутри PDF не работают — оставляем текст.
    body = re.sub(r'<a href="(?!https?:)[^"#]*\.md(#[^"]*)?">(.*?)</a>', r"\2", body)
    # Крупные части начинаются с новой страницы.
    for title in ("Что строим", "Шпаргалка и чек-лист"):
        body = body.replace(f'<h2 id="{slugify_unicode(title, "-")}">', f'<h2 class="chapter" id="{slugify_unicode(title, "-")}">')
    return (
        '<!DOCTYPE html><html lang="ru"><head><meta charset="utf-8">'
        f"<title>TV Studio: руководство пользователя</title><style>{CSS}</style></head>"
        f"<body>{body}</body></html>"
    )


def main():
    with open(SRC, encoding="utf-8") as f:
        html = to_html(f.read())
    with open(TMP, "w", encoding="utf-8") as f:
        f.write(html)
    try:
        subprocess.run(
            [
                browser(),
                "--headless",
                "--disable-gpu",
                "--no-pdf-header-footer",
                "--allow-file-access-from-files",
                f"--print-to-pdf={OUT}",
                "file:///" + TMP.replace("\\", "/"),
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=180,
        )
    finally:
        os.remove(TMP)
    print(OUT)


if __name__ == "__main__":
    main()
