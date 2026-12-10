#!/usr/bin/env python3
"""Make setup-guide.pdf from setup-guide.md, for Letter paper.

    python3 docs/setup-guide/make-pdf.py [BROWSER]

Uses a Chromium browser (Microsoft Edge or Google Chrome) to print. Knows
only the Markdown this guide uses: headings, paragraphs, lists with indented
blocks, tables, quotes, rules, pictures, bold, italic, code and <links>.
"""
import html
import os
import re
import subprocess
import sys
import tempfile
import urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
BROWSERS = ['/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
            '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome']
CSS = """
@page { size: Letter; margin: 0.6in 0.65in 0.7in;
  @bottom-left { content: 'ICON Emulator: setup guide'; font: 8.5pt -apple-system, 'Segoe UI', sans-serif; color: #666 }
  @bottom-right { content: counter(page); font: 8.5pt -apple-system, 'Segoe UI', sans-serif; color: #666 } }
@page :first { @bottom-left { content: '' } @bottom-right { content: '' } }
body { font: 10.5pt/1.45 -apple-system, 'Segoe UI', sans-serif; color: #1a1a1a; margin: 0 }
h1 { font-size: 27pt; line-height: 1.15; margin: 0 0 10pt }
h2 { font-size: 18pt; margin: 22pt 0 8pt; padding-bottom: 4pt; border-bottom: 2pt solid #0a2fb8; color: #0a2fb8 }
h3 { font-size: 13.5pt; margin: 16pt 0 6pt }
h2, h3, .lead { break-after: avoid }
h2.page { break-before: page; margin-top: 0 }
h3.page { break-before: page; margin-top: 0 }
p { margin: 0 0 7pt; orphans: 3; widows: 3 }
ol, ul { margin: 0 0 8pt; padding-left: 20pt }
li { margin-bottom: 7pt; break-inside: avoid }
li:has(table) { break-inside: auto } li:has(table) > p:first-child { break-after: avoid }
.lead + p { break-after: avoid }
li > p:last-child { margin-bottom: 0 }
figure { margin: 5pt 0 9pt; break-inside: avoid }
figure img { display: block; max-width: 100%; width: 6.2in; border: 0.6pt solid #c4c4c4; border-radius: 5pt }
figure.login img { width: 5.65in }
figure.screen img { width: 4.9in }
p:has(+ figure) { break-after: avoid }
td.short { white-space: nowrap }
table { border-collapse: collapse; width: calc(100% - 1pt); margin: 5pt 0 10pt; font-size: 9.6pt; break-inside: avoid }
th, td { border: 0.6pt solid #cfcfcf; padding: 4pt 7pt; text-align: left; vertical-align: top }
th { background: #eef1fb }
code { font: 0.92em Menlo, Consolas, monospace; background: #f1f1f1; padding: 0.5pt 3pt; border-radius: 3pt; overflow-wrap: anywhere }
blockquote { margin: 6pt 0 10pt; padding: 7pt 11pt; background: #fff7dd; border-left: 3.5pt solid #e3a600; break-inside: avoid }
blockquote p { margin: 0 }
a { color: #0a2fb8; text-decoration: none }
.cover { margin: 14pt 0 0 } .cover img { width: 5.6in; border-radius: 6pt }
.toc { columns: 2; list-style: none; padding: 0; font-size: 10pt } .toc li { margin-bottom: 3pt } .toc .sub { padding-left: 14pt; color: #444 }
"""


def inline(t):
    keep = []

    def stash(h):
        keep.append(h)
        return '\0%d\0' % (len(keep) - 1)
    t = re.sub(r'`([^`]+)`', lambda m: stash('<code>%s</code>' % html.escape(m[1])), t)
    t = re.sub(r'<(https?://[^>]+)>', lambda m: stash('<a href="%s">%s</a>' % (m[1], html.escape(m[1]))), t)
    t = html.escape(t, quote=False)
    t = re.sub(r'\*\*(.+?)\*\*', r'<strong>\1</strong>', t)
    t = re.sub(r'\*(.+?)\*', r'<em>\1</em>', t)
    while '\0' in t:
        t = re.sub('\0(\\d+)\0', lambda m: keep[int(m[1])], t)
    return t


def cells(line):
    return [inline(c.strip()) for c in line.strip().strip('|').split('|')]


def slug(t):
    return re.sub(r'[^a-z0-9]+', '-', t.lower()).strip('-')


def blocks(lines, heads):
    out, i = [], 0
    while i < len(lines):
        s = lines[i]
        if not s.strip() or s.strip() == '---':
            i += 1
        elif m := re.match(r'(#+) (.*)', s):
            n, t = len(m[1]), m[2]
            heads.append((n, t))
            new = n == 2 and t[:2] in ('4.', '5.', '6.') or t == 'Quick reference'
            new = new or n == 3 and t[:2] in ('4B', '4C', '5B', '5C')
            out.append('<h%d id="%s"%s>%s</h%d>' % (n, slug(t), ' class="page"' if new else '', inline(t), n))
            i += 1
        elif m := re.fullmatch(r'!\[(.*?)\]\((.*?)\)', s.strip()):
            kind = next((k for k, w in (('form', 'setup|first-launch'), ('ready', 'ready'), ('login', 'login|fileserver'), ('screen', 'title')) if re.search(w, m[2])), '')
            out.append('<figure class="%s"><img src="%s" alt="%s"></figure>' % (kind, m[2], html.escape(m[1])))
            i += 1
        elif s.startswith('|'):
            j = i
            while j < len(lines) and lines[j].startswith('|'):
                j += 1
            head, rows = cells(lines[i]), [cells(r) for r in lines[i + 2:j]]
            h = '<tr>%s</tr>' % ''.join('<th>%s</th>' % c for c in head) if any(head) else ''
            # An empty first cell belongs to the row above it.
            span = [1] * len(rows)
            for k in range(len(rows) - 1, 0, -1):
                if not rows[k][0]:
                    span[k - 1] += span[k]
                    span[k] = 0
            body = ''
            for k, r in enumerate(rows):
                first = '<td rowspan="%d">%s</td>' % (span[k], r[0]) if span[k] else ''
                body += '<tr>%s%s</tr>' % (first, ''.join('<td%s>%s</td>' % (' class="short"' if re.fullmatch(r'\d+ MB|<code>[^<]{1,45}</code>', c) else '', c) for c in r[1:]))
            out.append('<table>%s%s</table>' % (h, body))
            i = j
        elif s.startswith('>'):
            j = i
            while j < len(lines) and lines[j].startswith('>'):
                j += 1
            out.append('<blockquote>%s</blockquote>' % blocks([x[1:].lstrip() for x in lines[i:j]], heads))
            i = j
        elif m := re.match(r'(\d+\.|-) +', s):
            tag, items = 'ul' if m[1] == '-' else 'ol', []
            while i < len(lines) and (m := re.match(r'(\d+\.|-) +', lines[i])):
                w, item = len(m[0]), [lines[i][len(m[0]):]]
                i += 1
                while i < len(lines) and (lines[i].startswith(' ' * w) or not lines[i].strip()):
                    item.append(lines[i][w:])
                    i += 1
                items.append('<li>%s</li>' % blocks(item, heads))
            out.append('<%s>%s</%s>' % (tag, ''.join(items), tag))
        else:
            j = i
            while j < len(lines) and lines[j].strip() and not re.match(r'(#|\||>|!\[|\d+\. |- )', lines[j]):
                j += 1
            t = ' '.join(lines[i:j])
            lead = re.fullmatch(r'\*\*[^*]+\*\*', t)
            out.append('<p%s>%s</p>' % (' class="lead"' if lead else '', inline(t)))
            i = j
    return '\n'.join(out)


def main():
    browser = sys.argv[1] if len(sys.argv) > 1 else next((b for b in BROWSERS if os.path.exists(b)), None)
    if not browser:
        raise SystemExit('No Edge or Chrome found: give the path of one')
    heads = []
    body = blocks(open(os.path.join(HERE, 'setup-guide.md'), encoding='utf-8').read().split('\n'), heads)
    toc = ''.join('<li%s><a href="#%s">%s</a></li>' % (' class="sub"' if n == 3 else '', slug(t), inline(t)) for n, t in heads if n > 1)
    cover = '<div class="cover"><img src="images/icon2-desktop.png" alt=""></div><p class="lead" style="margin-top:14pt"><strong>Contents</strong></p><ul class="toc">%s</ul>' % toc
    first = body.index('<h2')
    body = body[:first] + cover + body[first:].replace('<h2 id', '<h2 class="page" id', 1)
    page = '<!doctype html><html lang="en"><meta charset="utf-8"><title>ICON Emulator: setup guide</title><style>%s</style>%s</html>' % (CSS, body.replace('src="images/', 'src="file://%s/images/' % urllib.parse.quote(HERE)))
    pdf = os.path.join(HERE, 'setup-guide.pdf')
    with tempfile.TemporaryDirectory() as d:
        f = os.path.join(d, 'guide.html')
        open(f, 'w', encoding='utf-8').write(page)
        subprocess.run([browser, '--headless=new', '--disable-gpu', '--no-first-run', '--allow-file-access-from-files', '--user-data-dir=' + d + '/profile',
                        '--no-pdf-header-footer', '--generate-pdf-document-outline', '--print-to-pdf=' + pdf, 'file://' + f], check=True, capture_output=True, timeout=120)
    print(pdf, os.path.getsize(pdf), 'bytes')


main()
