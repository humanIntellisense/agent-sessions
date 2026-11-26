#!/usr/bin/env python3
"""Turn a `tmux capture-pane -e -p` dump into a framed HTML page for a screenshot.

usage: ansi2html.py <capture.ansi> <out.html> <cols> <frame: phone|window> [title]
"""
import html
import re
import sys

BG = "#1e1e2e"
FG = "#cdd6f4"
BASIC = ["#45475a", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#bac2de",
         "#585b70", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#a6adc8"]


def xterm256(n):
    if n < 16:
        return BASIC[n]
    if n < 232:
        n -= 16
        steps = [0, 95, 135, 175, 215, 255]
        return "#%02x%02x%02x" % (steps[n // 36], steps[n // 6 % 6], steps[n % 6])
    v = 8 + (n - 232) * 10
    return "#%02x%02x%02x" % (v, v, v)


def apply(codes, st):
    i = 0
    while i < len(codes):
        c = codes[i]
        if c == 0:
            st.update(fg=None, bg=None, bold=False, dim=False)
        elif c == 1:
            st["bold"] = True
        elif c == 2:
            st["dim"] = True
        elif c == 22:
            st["bold"] = st["dim"] = False
        elif c in (38, 48) and i + 1 < len(codes):
            key = "fg" if c == 38 else "bg"
            if codes[i + 1] == 2 and i + 4 < len(codes):
                st[key] = "#%02x%02x%02x" % tuple(codes[i + 2:i + 5])
                i += 4
            elif codes[i + 1] == 5 and i + 2 < len(codes):
                st[key] = xterm256(codes[i + 2])
                i += 2
        elif c == 39:
            st["fg"] = None
        elif c == 49:
            st["bg"] = None
        elif 30 <= c <= 37:
            st["fg"] = BASIC[c - 30]
        elif 90 <= c <= 97:
            st["fg"] = BASIC[c - 90 + 8]
        elif 40 <= c <= 47:
            st["bg"] = BASIC[c - 40]
        i += 1


def line_html(line, cols):
    st = dict(fg=None, bg=None, bold=False, dim=False)
    out, width = [], 0
    for part in re.split(r"(\x1b\[[0-9;]*m)", line):
        if part.startswith("\x1b["):
            apply([int(x) if x else 0 for x in part[2:-1].split(";")], st)
            continue
        if not part:
            continue
        style = []
        if st["fg"]:
            style.append("color:" + st["fg"])
        if st["bg"]:
            style.append("background:" + st["bg"])
        if st["bold"]:
            style.append("font-weight:700")
        if st["dim"]:
            style.append("opacity:.6")
        out.append('<span style="%s">%s</span>' % (";".join(style), html.escape(part)))
        width += len(part)
    if width < cols:
        out.append(" " * (cols - width))
    return "".join(out)


def main():
    src, dst, cols, frame = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
    title = sys.argv[5] if len(sys.argv) > 5 else ""
    lines = open(src, encoding="utf-8").read().rstrip("\n").split("\n")
    body = "\n".join(line_html(l, cols) for l in lines)
    if frame == "phone":
        chrome = '<div class="phone"><div class="notch"></div><pre>%s</pre></div>' % body
    else:
        chrome = ('<div class="win"><div class="bar"><i></i><i></i><i></i><span>%s</span></div>'
                  '<pre>%s</pre></div>') % (html.escape(title), body)
    page = """<!doctype html><meta charset="utf-8"><style>
html,body{margin:0;background:transparent}
body{padding:28px;display:inline-block}
pre{margin:0;font:15px/1.32 'JetBrainsMono NFM','JetBrains Mono','DejaVu Sans Mono',monospace;
    color:%(fg)s;background:%(bg)s;white-space:pre;padding:10px 12px}
.win{border-radius:12px;overflow:hidden;background:%(bg)s;box-shadow:0 0 0 1px #313244}
.bar{height:34px;background:#181825;display:flex;align-items:center;gap:8px;padding:0 14px;
     font:13px system-ui,sans-serif;color:#7f849c}
.bar i{width:12px;height:12px;border-radius:50%%;background:#f38ba8;display:inline-block}
.bar i:nth-child(2){background:#f9e2af}.bar i:nth-child(3){background:#a6e3a1}
.bar span{margin-left:10px}
.phone{border-radius:38px;border:12px solid #11111b;background:%(bg)s;overflow:hidden;
       box-shadow:0 0 0 2px #313244;padding-top:30px;position:relative}
.notch{position:absolute;top:10px;left:50%%;width:90px;height:16px;margin-left:-45px;
       border-radius:10px;background:#11111b}
.phone pre{padding:4px 8px 18px}
</style>%(chrome)s""" % dict(fg=FG, bg=BG, chrome=chrome)
    open(dst, "w", encoding="utf-8").write(page)


main()
