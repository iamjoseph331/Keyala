#!/usr/bin/env python3
"""Keyala R6-style phone mockup generator for Design canvas artboards.

Writes project/canvas.json and one .dc.html per board into the folder given
as argv[1] (default: this script's folder). Phones are 390x844, dark R6 theme.
"""
import json, sys, datetime, pathlib, re

ROOT = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else pathlib.Path(__file__).parent)
P = ROOT / "project"

# R6 tokens (from KEYALA-28 canvas)
BG, PANEL, LINE, TEXT, MUTED = "#171613", "#24221F", "#3A3732", "#FAF7F2", "#B3AB9E"
ACC, ACC_INK, WARN, RED = "#8CC29E", "#10241A", "#FFB866", "#FF8A80"
FONT = "-apple-system,'SF Pro Text','PingFang TC','Hiragino Sans',system-ui,sans-serif"

def svg(d, size=24, stroke=TEXT, sw=2, fill="none"):
    return (f'<svg width="{size}" height="{size}" viewBox="0 0 24 24" fill="{fill}" stroke="{stroke}" '
            f'stroke-width="{sw}" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" '
            f'style="display:block;flex:none"><path d="{d}"/></svg>')

I = {
    "inbox": "M4 13.5L6.2 6h11.6l2.2 7.5V18a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1zM4 13.5h4.5l1 2h5l1-2H20",
    "apps": "M4.5 4.5h6v6h-6zM13.5 4.5h6v6h-6zM4.5 13.5h6v6h-6zM13.5 13.5h6v6h-6z",
    "keys": "M20 12a4 4 0 1 1-8 0a4 4 0 0 1 8 0zM12 12H3M6 12v3M9 12v2",
    "term": "M3.5 5.5h17v13h-17zM7 10l3 2.5L7 15M12.5 15h4.5",
    "chev": "M9 6l6 6-6 6", "down": "M6 9l6 6 6-6",
    "clock": "M12 7.5V12l3 2M20.5 12a8.5 8.5 0 1 1-17 0a8.5 8.5 0 0 1 17 0z",
    "hand": "M8 11V5.5a1.5 1.5 0 0 1 3 0V11M11 10V4a1.5 1.5 0 0 1 3 0v6M14 10V5.5a1.5 1.5 0 0 1 3 0V13c0 4.5-2.5 8-6.5 8c-3 0-4.5-2-6-5l-1-2a1.5 1.5 0 0 1 2.6-1.5L8 14",
    "check": "M5 12.5l4.5 4.5L19 7.5", "plus": "M12 5v14M5 12h14", "x": "M6.5 6.5l11 11M17.5 6.5l-11 11",
    "warn": "M12 4l9 16H3zM12 10v4M12 17h.01", "minus": "M6 12h12", "lock": "M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3",
    "refresh": "M19.5 12a7.5 7.5 0 1 1-2.2-5.3M19.5 4.5v4h-4",
}
GEM = ('<span style="width:{s}px;height:{s}px;border-radius:{r}px;background:#1E2A44;display:flex;align-items:center;'
       'justify-content:center;flex:none"><svg width="{i}" height="{i}" viewBox="0 0 24 24" aria-hidden="true">'
       '<path d="M12 2.5c.7 5 3.9 8.3 9.5 9.5-5.6 1.2-8.8 4.5-9.5 9.5-.7-5-3.9-8.3-9.5-9.5 5.6-1.2 8.8-4.5 9.5-9.5z" '
       'fill="#8AB4F8"/></svg></span>')
def gem(s=16): return GEM.format(s=s, r=max(4, s // 4), i=int(s * .7))

def tile(size=36, icon="term"):
    return (f'<span style="width:{size}px;height:{size}px;border-radius:{size*.28:.0f}px;background:#2E3B33;display:flex;'
            f'align-items:center;justify-content:center;flex:none">{svg(I[icon], int(size*.55), ACC, 1.8)}</span>')

def badge(text="Local agent", color=ACC, bg="#22352A"):
    return (f'<span style="display:inline-flex;align-items:center;gap:4px;font-size:11px;font-weight:700;letter-spacing:.02em;'
            f'color:{color};background:{bg};border-radius:6px;padding:2px 6px;flex:none">{svg(I["term"], 12, color, 2)}{text}</span>')

def selftag():
    return f'<span style="font-size:11px;font-weight:600;color:{MUTED};border:1px solid {LINE};border-radius:6px;padding:1px 5px;flex:none">self-reported</span>'

def status_bar():
    bars = "".join(f'<rect x="{i*4.5}" y="{9-i*2.5}" width="3" height="{3+i*2.5}" rx="1" fill="#FEFEFE"/>' for i in range(4))
    return ('<div style="position:absolute;top:0;left:0;right:0;height:54px;display:flex;align-items:center;justify-content:space-between;'
            'padding:4px 34px 0 44px;box-sizing:border-box;color:#FEFEFE"><span style="font-size:17px;font-weight:600">14:05</span>'
            f'<span style="display:flex;gap:6px;align-items:center"><svg width="17" height="12" viewBox="0 0 17 12" aria-hidden="true">{bars}</svg>'
            '<span style="width:25px;height:12px;border-radius:4px;background:#FEFEFE;color:#010101;font-size:9px;font-weight:700;display:flex;'
            'align-items:center;justify-content:center">78</span></span></div>')

def tab_bar(active):
    items = [("Inbox", "inbox"), ("Apps", "apps"), ("Keys", "keys")]
    out = []
    for name, ic in items:
        on = name == active
        c = ACC if on else TEXT
        out.append(f'<div style="flex:1;height:52px;border-radius:26px;{"background:#121110;" if on else ""}display:flex;flex-direction:column;'
                   f'align-items:center;justify-content:center;gap:2px;color:{c}">{svg(I[ic], 24, c)}<span style="font-size:11px;font-weight:600">{name}</span></div>')
    gear = ('<svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#FAF7F2" aria-hidden="true" style="display:block;flex:none">'
            '<circle cx="12" cy="12" r="8.2" stroke-width="3.4" stroke-dasharray="2.9 2.25"/><circle cx="12" cy="12" r="5.6" stroke-width="2.4"/>'
            '<circle cx="12" cy="12" r="2.1" stroke-width="1.6"/></svg>')
    out.append(f'<div style="flex:1;height:52px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:2px;color:{TEXT}">{gear}<span style="font-size:11px;font-weight:600">Settings</span></div>')
    return (f'<div style="position:absolute;left:22px;right:22px;bottom:22px;height:62px;border-radius:31px;background:#272521;border:1px solid {LINE};'
            f'display:flex;align-items:center;padding:0 5px;box-sizing:border-box">{"".join(out)}</div>')

def fab(icon="plus"):
    return (f'<div style="position:absolute;right:22px;bottom:100px;width:56px;height:56px;border-radius:28px;background:{ACC};display:flex;'
            f'align-items:center;justify-content:center;box-shadow:0 6px 18px rgba(0,0,0,.45)">{svg(I[icon], 26, ACC_INK, 2.4)}</div>')

def page_title(t):
    return f'<div style="display:flex;align-items:baseline;height:41px"><span style="font-size:34px;font-weight:700;letter-spacing:-.01em">{t}</span></div>'

def tab_screen(title, body, active, extra=""):
    """A main tab page: large title, body, tab bar, optional overlay html."""
    return (status_bar() + f'<div style="position:absolute;top:98px;left:20px;right:20px;bottom:0">{page_title(title)}'
            f'<div style="margin-top:14px;display:flex;flex-direction:column;gap:12px">{body}</div></div>' + tab_bar(active) + extra)

def nav_sheet(title, body, left="", right="Done", bottom=""):
    """A large sheet (presentationDetents .large): inline nav title."""
    l = f'<span style="color:{ACC};font-size:17px">{left}</span>' if left else "<span></span>"
    r = f'<span style="color:{ACC};font-size:17px;font-weight:600">{right}</span>' if right else "<span></span>"
    bot = (f'<div style="position:absolute;left:0;right:0;bottom:0;padding:12px 20px 34px;background:{BG};border-top:1px solid #2A2824;'
           f'display:flex;flex-direction:column;gap:8px">{bottom}</div>') if bottom else ""
    return (status_bar() + '<div style="position:absolute;top:54px;left:0;right:0;height:10px;background:#0B0B0A"></div>'
            f'<div style="position:absolute;top:62px;left:0;right:0;bottom:0;background:{BG};border-radius:14px 14px 0 0">'
            f'<div style="height:52px;display:grid;grid-template-columns:1fr auto 1fr;align-items:center;padding:0 18px">{l}'
            f'<span style="font-size:17px;font-weight:600">{title}</span><span style="justify-self:end">{r}</span></div>'
            f'<div style="padding:4px 20px 0;display:flex;flex-direction:column;gap:16px">{body}</div>{bot}</div>')

def dim(): return '<div style="position:absolute;inset:0;background:rgba(8,8,7,.62)"></div>'

def bottom_sheet(title, body, height, left="Cancel"):
    return (dim() + f'<div style="position:absolute;left:0;right:0;bottom:0;height:{height}px;background:#1F1D1A;border-radius:22px 22px 0 0;'
            f'border-top:1px solid {LINE};display:flex;flex-direction:column">'
            '<div style="width:36px;height:5px;border-radius:3px;background:#55514A;margin:7px auto 0"></div>'
            f'<div style="height:46px;display:grid;grid-template-columns:1fr auto 1fr;align-items:center;padding:0 18px">'
            f'<span style="color:{ACC};font-size:17px">{left}</span><span style="font-size:17px;font-weight:600">{title}</span><span></span></div>'
            f'<div style="padding:4px 20px 0;display:flex;flex-direction:column;gap:14px">{body}</div></div>')

def card(inner, pad="4px 0"):
    return f'<div style="background:{PANEL};border-radius:18px;padding:{pad}">{inner}</div>'

def kv(label, value, chevron=False, last=False, vcolor=TEXT):
    ch = svg(I["chev"], 14, MUTED, 2.2) if chevron else ""
    border = "" if last else f"border-bottom:1px solid #2F2C28;"
    return (f'<div style="display:flex;align-items:center;gap:10px;min-height:48px;margin:0 14px;{border}">'
            f'<span style="font-size:15px;color:{MUTED};flex:none">{label}</span><span style="flex:1"></span>'
            f'<span style="display:flex;align-items:center;gap:6px;font-size:15px;color:{vcolor};text-align:right">{value}</span>{ch}</div>')

def btn(text, kind="primary", icon=None):
    st = {"primary": f"background:{ACC};color:{ACC_INK};",
          "ghost": f"background:#2A2824;color:{TEXT};",
          "danger": f"background:#2A2824;color:{RED};",
          "off": f"background:#2A2824;color:#77716A;"}[kind]
    ic = svg(I[icon], 18, ACC_INK if kind == "primary" else RED, 2.2) if icon else ""
    return (f'<button type="button" style="flex:1;height:50px;border:0;border-radius:14px;{st}font:600 17px {FONT};display:flex;'
            f'align-items:center;justify-content:center;gap:8px">{ic}{text}</button>')

def phone(inner, light=False):
    return (f'<div style="position:relative;width:390px;height:844px;border-radius:48px;overflow:hidden;background:{BG};color:{TEXT};'
            f'box-shadow:0 0 0 1px #00000022,0 18px 40px rgba(30,40,30,.18);flex:none">{inner}</div>')

def caption(step, title, text):
    return (f'<div style="display:flex;flex-direction:column;gap:4px"><span style="font-size:15px;font-weight:700">'
            f'<span style="font-size:11px;font-weight:700;color:#fff;background:#3D7A57;border-radius:6px;padding:2px 7px;margin-right:8px">{step}</span>{title}</span>'
            f'<span style="font-size:13px;line-height:1.5;color:#4F5F54">{text}</span></div>')

def column(screen, step, title, text):
    return f'<div style="display:flex;flex-direction:column;gap:12px;width:390px">{screen}{caption(step, title, text)}</div>'

# Light tokens come from ios/Keyala/KeyalaApp.swift `adaptive(dark:light:)`.
LIGHT = {
    "#171613": "#FAF7F2", "#24221F": "#FFFFFF", "#3A3732": "#ECE6DC", "#FAF7F2": "#1F1B16", "#B3AB9E": "#7A7268",
    "#8CC29E": "#3D7A57", "#10241A": "#FFFFFF", "#FFB866": "#914D17", "#FF8A80": "#B3261E",
    "#121110": "#EFEAE1", "#272521": "#FFFFFF", "#2A2824": "#EFEAE1", "#77716A": "#A39B90", "#0B0B0A": "#D9D4CB",
    "#1F1D1A": "#F4F0E9", "#55514A": "#C9C2B6", "#2F2C28": "#F0EBE3", "#2E3B33": "#E3EFE6", "#22352A": "#E3EFE6",
    "#33302B": "#EFEAE1", "#4A463F": "#D9D2C6", "#6B665F": "#B8B0A4", "#151412": "#EFEAE1", "#2A1C05": "#FFFFFF",
    "#8A847C": "#A39B90", "#1E2A44": "#E8F0FE", "#8AB4F8": "#1A73E8", "#FEFEFE": "#000000", "#010101": "#FFFFFF",
    "#45413B": "#FFFFFF", "#2C2A26": "#FFFFFF", "#1A1917": "#EFEAE1",
    "rgba(8,8,7,.62)": "rgba(31,27,22,.32)", "rgba(58,55,50,.96)": "rgba(255,255,255,.94)",
    "rgba(0,0,0,.45)": "rgba(31,27,22,.16)", "rgba(0,0,0,.4)": "rgba(31,27,22,.16)",
}
def to_light(html):
    """Swap a dark phone to the app's light tokens. Terminals (no 48px phone radius) stay dark."""
    if "border-radius:48px" not in html: return html
    rx = re.compile("|".join(map(re.escape, sorted(LIGHT, key=len, reverse=True))))
    return rx.sub(lambda m: LIGHT[m.group(0)], html)

def board(title, eyebrow, h1, lead, cols, mode="dark", w=1764, h=1220):
    light = mode == "light"
    eyebrow += " · 日間" if light else " · 夜間"
    columns = [column(to_light(sc) if light else sc, st, t, tx) for sc, st, t, tx in cols]
    bg = "#E1E5DF" if light else "#ECEFEA"
    return f'''<!doctype html>
<html lang="zh-Hant">
<head>
<meta charset="utf-8">
<title>{title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<style>
body{{margin:0}}
</style>
</helmet>
<div style="width:{w}px;height:{h}px;box-sizing:border-box;padding:40px 48px;background:{bg};font-family:{FONT};color:#1F1B16;display:flex;flex-direction:column;gap:26px">
<div style="display:flex;flex-direction:column;gap:6px">
<div style="font-size:13px;font-weight:600;letter-spacing:.08em;color:#3D7A57">{eyebrow}</div>
<h1 style="margin:0;font-size:34px;font-weight:700">{h1}</h1>
<div style="font-size:15px;color:#3B352E;max-width:1300px;line-height:1.55">{lead}</div>
</div>
<div style="display:flex;gap:36px;align-items:flex-start">{"".join(columns)}</div>
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":{w},"height":{h}}}}}'>
class Component extends DCLogic {{
  renderVals() {{ return {{}}; }}
}}
</script>
</body>
</html>
'''

# ---------- shared rows ----------
def app_row(avatar, name, sub, right, tag=""):
    return (f'<div style="display:flex;align-items:center;gap:12px;height:64px;padding:0 14px">{avatar}'
            f'<span style="flex:1;display:flex;flex-direction:column;gap:3px;min-width:0"><span style="display:flex;align-items:center;gap:6px;font-size:17px;font-weight:600">{name}{tag}</span>'
            f'<span style="display:flex;align-items:center;gap:6px;font-size:13px;color:{MUTED}">{sub}</span></span>{right}</div>')

def letter(ch, color): return f'<span style="width:36px;height:36px;border-radius:10px;background:{color};display:flex;align-items:center;justify-content:center;font-size:16px;font-weight:700;color:#fff;flex:none">{ch}</span>'
OPENAI = ('<span style="width:16px;height:16px;border-radius:4px;display:flex;align-items:center;justify-content:center;flex:none;background:#0D0D0D">'
          '<svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="1.9" aria-hidden="true"><ellipse cx="12" cy="12" rx="8" ry="3.6"/>'
          '<ellipse cx="12" cy="12" rx="8" ry="3.6" transform="rotate(60 12 12)"/><ellipse cx="12" cy="12" rx="8" ry="3.6" transform="rotate(120 12 12)"/></svg></span>')
def spend(v, icon="hand"):
    return (f'<span style="display:flex;align-items:center;gap:8px;font-size:17px;font-weight:600;font-variant-numeric:tabular-nums">{v}'
            f'{svg(I[icon], 16, MUTED, 1.8)}</span>')
def ends(t, color=MUTED): return f'<span style="display:flex;align-items:center;gap:4px;color:{color}">{svg(I["clock"], 13, color, 2)}{t}</span>'

STORY = app_row(letter("S", "#4C6FAF"), "Story Studio", f"{OPENAI}OpenAI", spend("$0.42"))
AGENT = app_row(tile(), "Claude Code", f"{gem()}Gemini · {ends('Ends in 23 h')}", spend("$0.00"))

def agent_head(sub):
    return (f'<div style="display:flex;flex-direction:column;align-items:center;gap:8px;padding-top:6px">{tile(60)}'
            f'<div style="display:flex;align-items:center;gap:6px">{badge()}</div>'
            f'<div style="display:flex;align-items:center;gap:8px"><span style="font-size:22px;font-weight:700">Claude Code</span>{selftag()}</div>{sub}</div>')

# ---------- Board 1: pairing ----------
code_sheet = bottom_sheet("Connect", f'''
<label style="display:flex;flex-direction:column;gap:8px;font-size:13px;color:{MUTED}">Connection code
<input value="KY-7Q4M2XKD" aria-label="Connection code" style="height:52px;border-radius:14px;border:1px solid {ACC};background:{PANEL};color:{TEXT};font:600 22px ui-monospace,Menlo,monospace;letter-spacing:.08em;padding:0 16px;box-sizing:border-box"></label>
<div style="display:flex">{btn("Review")}</div>''', 300)
s1a = phone(tab_screen("Apps", card(STORY), "Apps", code_sheet))

pair_body = agent_head("") + card(
    kv("Data goes to", f"{gem()}Google Gemini") + kv("Key", "Personal Gemini ··1234", chevron=True) +
    kv("Each call", "Asks you first") + kv("Ends", "In 24 hours", last=True))
s1b = phone(nav_sheet("Review connection", pair_body, left="Cancel", right="",
                      bottom=f'<div style="display:flex">{btn("Connect")}</div><div style="display:flex">{btn("Deny", "danger")}</div>'))

toast = (f'<div style="position:absolute;top:58px;left:50%;transform:translateX(-50%);display:flex;align-items:center;gap:8px;background:#2E3B33;'
         f'color:{TEXT};font-size:15px;font-weight:600;border-radius:22px;padding:10px 16px;box-shadow:0 6px 18px rgba(0,0,0,.4);white-space:nowrap">'
         f'{svg(I["check"], 16, ACC, 2.4)}Connected Claude Code</div>')
s1c = phone(tab_screen("Apps", card(AGENT + STORY), "Apps", fab() + toast))

term = f'''<div style="width:390px;height:844px;box-sizing:border-box;border-radius:20px;background:#0E0F0E;color:#D8E0D8;box-shadow:0 0 0 1px #00000022,0 18px 40px rgba(30,40,30,.18);overflow:hidden;font:14px/1.7 ui-monospace,Menlo,monospace">
<div style="height:34px;background:#1C1D1B;display:flex;align-items:center;gap:7px;padding:0 14px"><span style="width:11px;height:11px;border-radius:6px;background:#FF5F57"></span><span style="width:11px;height:11px;border-radius:6px;background:#FEBC2E"></span><span style="width:11px;height:11px;border-radius:6px;background:#28C840"></span><span style="margin-left:10px;font-size:12px;color:#8A928A">Terminal</span></div>
<div style="padding:18px 18px;white-space:pre-wrap">$ keyala-agent pair --vendor gemini

Open Keyala on your phone and enter:

  <span style="font-size:22px;font-weight:700;color:{ACC}">KY-7Q4M2XKD</span>
  expires in 10 min

Waiting for your phone…

<span style="color:{ACC}">Connected.</span> Check before saving:
  Account  j•••@g•••.com
  Vendor   Google Gemini
  Key      Personal Gemini ··1234
  Ends     Dec 13, 14:05

Save to Keychain? [Enter = yes / Ctrl-C = no]
<span style="background:#D8E0D8;color:#0E0F0E"> </span></div></div>'''

b1 = ("KFA 配對", "KFA · 配對", "Agent 在電腦上出 8 碼，手機看清楚是誰、送去哪裡再連線",
           "沿用 Apps ＋ → Connect 與 Review connection，不新增頁面。配對時只能「每次都問」；接下來 N 次與預算在第一筆請求時才給。",
           [(term, "電腦", "adapter 顯示配對碼並回顯綁定", "KY- 後 8 碼、10 分鐘到期。手機批准後，終端機顯示遮罩帳號、vendor、Key 名稱與末四碼，按 Enter 才寫進 Keychain，防止被別人的帳號綁走。"),
            (s1a, "①", "輸入或掃描", "同一個欄位接受 KY- 4 碼（App）與 8 碼（Agent），大小寫不拘；深連結 keyala://connect/KY-… 也一樣。"),
            (s1b, "②", "Review connection（Agent 版）", "標「Local agent」＋ client_label，旁邊「self-reported」：名稱由電腦自報，不宣稱已驗證。不顯示來源網址與 Unverified app 警告。Key 只列該 vendor 的 Key，不經 OpenRouter。"),
            (s1c, "③", "連上了", "一行 toast 2–3 秒。清單列用終端機圖示標示 Agent（不加徽章）；右側照 R6 是花費＋政策圖示，第二行把「Ends in 23 h」放在供應商後面。")])

# ---------- Board 2: approve ----------
push = (f'<div style="position:absolute;top:50px;left:10px;right:10px;background:rgba(58,55,50,.96);border-radius:20px;padding:12px 14px;display:flex;gap:10px;'
        f'align-items:center;box-shadow:0 8px 22px rgba(0,0,0,.45)"><span style="width:38px;height:38px;border-radius:9px;background:{ACC};display:flex;align-items:center;justify-content:center;flex:none">'
        f'{svg(I["keys"], 22, ACC_INK, 2.2)}</span><span style="flex:1;display:flex;flex-direction:column;gap:2px"><span style="display:flex;justify-content:space-between;font-size:15px;font-weight:600">Keyala<span style="font-size:13px;font-weight:400;color:{MUTED}">now</span></span>'
        f'<span style="font-size:15px">Open Keyala to review a request</span></span></div>')
req_row = app_row(tile(), "Claude Code", f"{gem()}gemini-3.6-flash", f'<span style="display:flex;flex-direction:column;align-items:flex-end;gap:2px"><span style="font-size:17px;font-weight:600">$0.07</span><span style="font-size:12px;color:{WARN}">Pending</span></span>', badge())
s2a = phone(tab_screen("Inbox", card(req_row), "Inbox", push))

def pill(t, c, bg): return f'<span style="font-size:12px;font-weight:700;color:{c};background:{bg};border-radius:10px;padding:3px 9px">{t}</span>'
review_body = agent_head(
    f'<div style="display:flex;align-items:center;gap:6px;font-size:15px">→ {gem()} Google Gemini<span style="color:{MUTED}">· gemini-3.6-flash</span></div>'
    f'{pill("Pending", "#2A1C05", WARN)}<div style="font-size:40px;font-weight:600;font-variant-numeric:tabular-nums;line-height:1.1">$0.07</div>'
    f'<div style="font-size:13px;color:{MUTED};margin-top:-6px">Estimated cost</div>') + card(
    f'''<div style="display:flex;flex-direction:column;gap:10px;padding:14px">
<span style="font-size:17px;font-weight:600">What it sends</span>
<span style="font-size:12px;font-weight:600;color:{MUTED}">user</span>
<span style="font-size:15px;line-height:1.45">Summarize why backend/tests/flow.rs fails after the agent grant change and suggest the smallest fix.</span>
<span style="display:flex;align-items:center;justify-content:space-between;font-size:15px;color:{ACC};border-top:1px solid #2F2C28;padding-top:10px">Full request · 2,140 chars{svg(I["down"], 14, ACC, 2.2)}</span></div>''', "0") + card(
    kv("Allow", f'This call only {svg(I["down"], 12, TEXT, 2.4)}', last=True))
s2b = phone(nav_sheet("Review request", review_body, bottom=f'<div style="display:flex;gap:12px">{btn("Deny", "danger")}{btn("Allow")}</div>'))

def radio(label, on=False, sub=""):
    dot = (f'<span style="width:22px;height:22px;border-radius:11px;border:2px solid {ACC if on else "#6B665F"};display:flex;align-items:center;justify-content:center;box-sizing:border-box;flex:none">'
           + (f'<span style="width:10px;height:10px;border-radius:5px;background:{ACC}"></span>' if on else "") + '</span>')
    s = f'<span style="font-size:13px;color:{MUTED}">{sub}</span>' if sub else ""
    return (f'<div style="display:flex;align-items:center;gap:12px;min-height:52px;margin:0 14px;border-bottom:1px solid #2F2C28">{dot}'
            f'<span style="flex:1;display:flex;flex-direction:column;gap:2px"><span style="font-size:17px">{label}</span>{s}</span></div>')
stepper = (f'<div style="display:flex;align-items:center;gap:12px;min-height:52px;margin:0 14px"><span style="flex:1;font-size:17px">5 calls</span>'
           f'<span style="display:flex;background:#33302B;border-radius:9px">'
           f'<button type="button" aria-label="Fewer" style="width:46px;height:34px;border:0;background:none;display:flex;align-items:center;justify-content:center">{svg(I["minus"], 16, TEXT, 2.4)}</button>'
           f'<button type="button" aria-label="More" style="width:46px;height:34px;border:0;border-left:1px solid #4A463F;background:none;display:flex;align-items:center;justify-content:center">{svg(I["plus"], 16, TEXT, 2.4)}</button></span></div>')
policy_body = (card(radio("Once") + radio("Next calls", True, "Includes this call") + stepper + "") +
               card(radio("Budget", sub="Includes this call"), "4px 0 0") +
               f'<div style="display:flex">{btn("Use this access")}</div>')
s2c = phone(nav_sheet("Review request", review_body) + bottom_sheet("Access for this agent", policy_body, 520))

def hist(name_tag, sub, amount, st, stc, stbg):
    return app_row(tile(), "Claude Code", sub, f'<span style="display:flex;flex-direction:column;align-items:flex-end;gap:3px"><span style="font-size:17px;font-weight:600;font-variant-numeric:tabular-nums">{amount}</span>{pill(st, stc, stbg)}</span>')
hist_rows = (hist("", f"{gem()}14:02", "$0.038", "Done", ACC, "#22352A") +
             hist("", f"{gem()}13:58", "$0.041", "Done", ACC, "#22352A") +
             hist("", f"{gem()}13:41", "$0.07 est.", "Uncertain", "#2A1C05", WARN) +
             hist("", f"{gem()}13:20", "—", "Denied", TEXT, "#3A3732"))
s2d = phone(tab_screen("Inbox", f'<div style="font-size:13px;font-weight:600;color:{MUTED};letter-spacing:.04em">TODAY</div>' + card(hist_rows) +
            f'<div style="display:flex;gap:8px;align-items:flex-start;font-size:13px;line-height:1.5;color:{WARN}">{svg(I["warn"], 16, WARN, 2)}<span>Uncertain: final cost unknown. Not retried.</span></div>', "Inbox"))

b2 = ("KFA 請求批准", "KFA · 請求批准", "跟一般 App 同樣的「這一次／接下來 N 次／預算」，只是沒有信任",
           "沿用 Review request＋Access 表單。Agent 請求一律打開審核（不能滑動放行），頂部多一行身分與資料去向。",
           [(s2a, "①", "推播不含內容", "推播只寫「Open Keyala to review a request」，不含 prompt、模型、金額；Inbox 列帶「Local agent」徽章與模型。"),
            (s2b, "②", "Review request（Agent 版）", "頂部：Local agent＋Claude Code（self-reported）＋「→ Google Gemini」。完整內容照現有方式顯示，32 KB 內可整份讀完。預設「This call only」。"),
            (s2c, "③", "選擇範圍：沒有 Trust", "只有 Once／Next calls／Budget。「Next calls」與「Budget」都包含這一次（5 = 這一次＋之後 4 次）。伺服器也會擋 trust（trust_not_allowed）。範圍跟著連線 24 小時結束。"),
            (s2d, "④", "之後的呼叫與結果", "範圍內的呼叫自動放行；剩餘次數只在連線詳情顯示（請求紀錄沒有放行來源，Codex 12/12）。狀態與 Agent 端一致：Done／Denied／Expired／Uncertain（不自動重送）。")])

# ---------- Board 3: connection management ----------
EXPIRED = app_row(tile(), "Claude Code", f"{gem()}Gemini · {ends('Ended', WARN)}",
                  f'<span style="font-size:13px;font-weight:700;color:{WARN};border:1px solid {WARN}77;border-radius:8px;padding:4px 8px">Pair again</span>')
s3a = phone(tab_screen("Apps", card(AGENT + EXPIRED + STORY), "Apps", fab()))

detail_body = agent_head(f'<div style="font-size:15px;color:{MUTED}">{ends("Ends in 23 h")}</div>') + card(
    kv("Provider", f"{gem()}Google Gemini") + kv("Key", f'Personal Gemini ··1234 {svg(I["lock"], 14, MUTED, 2)}') +
    kv("Access", "Next calls · 4 left", chevron=True) + kv("Spent", "$0.08 · 3 calls", last=True))
s3b = phone(nav_sheet("Claude Code", detail_body, bottom=f'<div style="display:flex">{btn("Disconnect", "danger")}</div>'))

budget_row = (f'<div style="display:flex;align-items:center;gap:12px;min-height:52px;margin:0 14px"><span style="flex:1;font-size:17px">Future calls</span>'
              f'<span style="font-size:17px;font-variant-numeric:tabular-nums;background:#33302B;border-radius:9px;padding:6px 12px">$1.00</span></div>')
access_body = (card(radio("Once") + radio("Next calls") + radio("Budget", True) + budget_row) +
               f'<div style="display:flex">{btn("Apply access")}</div>')
s3c = phone(nav_sheet("Claude Code", detail_body) + bottom_sheet("Access for this agent", access_body, 470))

ended_body = agent_head(f'<div style="font-size:15px;color:{WARN}">{ends("Ended", WARN)}</div>') + card(
    kv("Provider", f"{gem()}Google Gemini") + kv("Key", "Personal Gemini ··1234") +
    kv("Access", "—", vcolor="#8A847C") + kv("Spent", "$0.31 · 11 calls", last=True)) + card(
    f'''<div style="display:flex;flex-direction:column;gap:8px;padding:14px"><span style="font-size:15px;font-weight:600">Pair again</span>
<span style="font:14px ui-monospace,Menlo,monospace;background:#151412;border-radius:8px;padding:8px 10px;color:{ACC}">keyala-agent pair --vendor gemini</span></div>''', "0")
s3d = phone(nav_sheet("Claude Code", ended_body, bottom=f'<div style="display:flex">{btn("Remove from list", "danger")}</div>'))

b3 = ("KFA 連線管理", "KFA · 連線管理", "Apps 清單裡看得到 Agent 還剩多久；詳情沒有 Change key、沒有 Trust",
           "沿用 R6 精簡列與 App 詳情。Agent 的 expires_at 是連線終點：到了就真的斷，不是「回到每次詢問」。",
           [(s3a, "①", "清單狀態", "進行中：「Ends in 23 h」。已結束：時間變琥珀「Ended」、右側「Pair again」。一般 App 列不變。"),
            (s3b, "②", "連線詳情", "Key 帶鎖，不提供 Change key（伺服器回 409 agent_grant_key）；改 Key 就重新配對。Access 可改，Disconnect 沿用撤銷。"),
            (s3c, "③", "改 Access", "同一張表單，沒有 Trust。預算是「之後的呼叫」可再花多少，不是總上限；跟著連線結束。"),
            (s3d, "④", "已結束", "說明怎麼重新配對（指令可複製）；歷史保留。按鈕「Remove from list」（等同撤銷）。")])

# ======================================================================
# Shared helpers for variants B and C
# ======================================================================
I.update({"back": "M15 5l-7 7 7 7", "copy": "M8 8h11v11H8zM5 15V5h10", "spark": "M12 3v4M12 17v4M3 12h4M17 12h4"})

def seg(opts, active, h=36):
    items = "".join(
        f'<span style="flex:1;border-radius:8px;display:flex;align-items:center;justify-content:center;font-size:14px;font-weight:600;'
        + (f'background:#45413B;color:{TEXT};box-shadow:0 1px 3px rgba(0,0,0,.4)' if o == active else f'color:{MUTED}') + f'">{o}</span>'
        for o in opts)
    return f'<div style="display:flex;gap:2px;background:#2A2824;border-radius:10px;padding:2px;height:{h}px;box-sizing:border-box">{items}</div>'

def bar(frac, color=ACC, h=6):
    return (f'<div style="height:{h}px;border-radius:{h//2}px;background:#33302B;overflow:hidden">'
            f'<div style="width:{max(frac, .015)*100:.1f}%;height:100%;background:{color};border-radius:{h//2}px"></div></div>')

def ring(frac, label, size=44, color=ACC):
    r = size / 2 - 3.5; c = 2 * 3.14159 * r
    return (f'<span style="position:relative;width:{size}px;height:{size}px;flex:none;display:block">'
            f'<svg width="{size}" height="{size}" viewBox="0 0 {size} {size}" aria-hidden="true" style="display:block;transform:rotate(-90deg)">'
            f'<circle cx="{size/2}" cy="{size/2}" r="{r}" fill="none" stroke="#33302B" stroke-width="4"/>'
            f'<circle cx="{size/2}" cy="{size/2}" r="{r}" fill="none" stroke="{color}" stroke-width="4" stroke-linecap="round" stroke-dasharray="{c*frac:.1f} {c:.1f}"/></svg>'
            f'<span style="position:absolute;inset:0;display:flex;align-items:center;justify-content:center;font-size:{size*.26:.0f}px;font-weight:700">{label}</span></span>')

def stat(label, value, vcolor=TEXT):
    return (f'<div style="flex:1;background:#2A2824;border-radius:12px;padding:8px 10px;display:flex;flex-direction:column;gap:2px;min-width:0">'
            f'<span style="font-size:11px;font-weight:600;color:{MUTED};letter-spacing:.03em">{label}</span>'
            f'<span style="font-size:15px;font-weight:600;color:{vcolor};white-space:nowrap;font-variant-numeric:tabular-nums">{value}</span></div>')

def section(t): return f'<div style="font-size:13px;font-weight:600;color:{MUTED};letter-spacing:.04em;margin:4px 0 -4px">{t}</div>'
def note(t, color=MUTED, icon=None):
    ic = svg(I[icon], 16, color, 2) if icon else ""
    return f'<div style="display:flex;gap:8px;align-items:flex-start;font-size:13px;line-height:1.5;color:{color}">{ic}<span>{t}</span></div>'
def mono(t, color=ACC):
    return (f'<span style="display:flex;align-items:center;justify-content:space-between;font:14px ui-monospace,Menlo,monospace;background:#151412;'
            f'border-radius:8px;padding:9px 10px;color:{color}">{t}{svg(I["copy"], 15, MUTED, 2)}</span>')

def push_page(title, body, back, active, extra="", large=True):
    nav = (f'<div style="position:absolute;top:54px;left:0;right:0;height:44px;display:flex;align-items:center;gap:2px;padding:0 10px;'
           f'color:{ACC};font-size:17px">{svg(I["back"], 22, ACC, 2.4)}{back}</div>')
    head = page_title(title) if large else ""
    return (status_bar() + nav + f'<div style="position:absolute;top:100px;left:20px;right:20px;bottom:0">{head}'
            f'<div style="margin-top:12px;display:flex;flex-direction:column;gap:12px">{body}</div></div>' + tab_bar(active) + extra)

def menu(items, style):
    rows = []
    for it in items:
        if it == "-":
            rows.append('<div style="height:7px;background:#1A1917"></div>'); continue
        label, sub, on = it
        s = f'<span style="font-size:13px;color:{MUTED}">{sub}</span>' if sub else ""
        rows.append(f'<div style="display:flex;align-items:center;gap:10px;padding:10px 16px;border-bottom:1px solid #3A3732">'
                    f'<span style="width:16px;flex:none">{svg(I["check"], 16, TEXT, 2.6) if on else ""}</span>'
                    f'<span style="flex:1;display:flex;flex-direction:column;gap:2px"><span style="font-size:17px">{label}</span>{s}</span></div>')
    return (f'<div style="position:absolute;{style};width:300px;background:#2C2A26;border-radius:14px;overflow:hidden;'
            f'box-shadow:0 12px 36px rgba(0,0,0,.45)">{"".join(rows)}</div>')

def split_btn(text):
    return (f'<div style="flex:2;display:flex;height:50px;border-radius:14px;overflow:hidden;background:{ACC};color:{ACC_INK};font:600 17px {FONT}">'
            f'<span style="flex:1;display:flex;align-items:center;justify-content:center">{text}</span>'
            f'<span style="width:52px;border-left:1px solid #10241A33;display:flex;align-items:center;justify-content:center">{svg(I["down"], 18, ACC_INK, 2.4)}</span></div>')

def row1(x): return f'<div style="display:flex;gap:12px">{x}</div>'

def mini_head(right=""):
    return (f'<div style="display:flex;align-items:center;gap:12px">{tile(44)}<span style="flex:1;display:flex;flex-direction:column;gap:3px">'
            f'<span style="display:flex;align-items:center;gap:6px;font-size:17px;font-weight:600">Claude Code{selftag()}</span>'
            f'<span style="display:flex;align-items:center;gap:6px;font-size:13px;color:{MUTED}">{badge()}→ {gem(14)} Google Gemini</span></span>{right}</div>')

PROMPT = "Summarize why backend/tests/flow.rs fails after the agent grant change and suggest the smallest fix."
def content_card(lines=3):
    return card(f'''<div style="display:flex;flex-direction:column;gap:8px;padding:14px">
<span style="font-size:15px;font-weight:600">What it sends</span>
<span style="font-size:15px;line-height:1.45;display:-webkit-box;-webkit-line-clamp:{lines};-webkit-box-orient:vertical;overflow:hidden">{PROMPT}</span>
<span style="display:flex;align-items:center;justify-content:space-between;font-size:15px;color:{ACC};border-top:1px solid #2F2C28;padding-top:9px">Full request · 2,140 chars{svg(I["down"], 14, ACC, 2.2)}</span></div>''', "0")

def amount(v="$0.07", sub="Estimated · gemini-3.6-flash"):
    return (f'<div style="display:flex;align-items:flex-end;justify-content:space-between"><span style="display:flex;flex-direction:column;gap:2px">'
            f'<span style="font-size:40px;font-weight:600;font-variant-numeric:tabular-nums;line-height:1.05">{v}</span>'
            f'<span style="font-size:13px;color:{MUTED}">{sub}</span></span>{pill("Pending", "#2A1C05", WARN)}</div>')

# ======================================================================
# Variant B: Agents segment — sessions as cards with time and usage meters
# ======================================================================
APPSEG = seg(["Apps", "Agents"], "Agents")

def b_session(time_txt="Ends in 23 h 58 m", frac=.999, access="Each call", calls="0", spent="$0.00", meter=None):
    m = ""
    if meter:
        lbl, f = meter
        m = (f'<div style="display:flex;flex-direction:column;gap:6px"><span style="display:flex;justify-content:space-between;font-size:13px;color:{MUTED}">'
             f'<span>{lbl}</span></span>{bar(f)}</div>')
    return card(f'''<div style="padding:14px;display:flex;flex-direction:column;gap:12px">
<div style="display:flex;align-items:center;gap:12px">{tile(40)}<span style="flex:1;display:flex;flex-direction:column;gap:3px">
<span style="display:flex;align-items:center;gap:6px;font-size:17px;font-weight:600">Claude Code{badge()}</span>
<span style="display:flex;align-items:center;gap:6px;font-size:13px;color:{MUTED}">{gem(14)}Personal Gemini ··1234</span></span>{svg(I["chev"], 16, MUTED, 2.2)}</div>
<div style="display:flex;flex-direction:column;gap:6px"><span style="display:flex;justify-content:space-between;font-size:13px">
<span style="display:flex;align-items:center;gap:5px;font-weight:600">{svg(I["clock"], 14, ACC, 2)}{time_txt}</span><span style="color:{MUTED}">Dec 13, 14:05</span></span>{bar(frac)}</div>
{m}<div style="display:flex;gap:8px">{stat("ACCESS", access)}{stat("CALLS", calls)}{stat("SPENT", spent)}</div></div>''', "0")

B_ENDED = card(f'''<div style="padding:14px;display:flex;align-items:center;gap:12px;opacity:.75">{tile(40)}<span style="flex:1;display:flex;flex-direction:column;gap:3px">
<span style="font-size:17px;font-weight:600">Claude Code</span>
<span style="font-size:13px;color:{MUTED}">Ended Dec 11 · $0.31</span></span>
<span style="font-size:13px;font-weight:700;color:{WARN};border:1px solid {WARN}77;border-radius:8px;padding:4px 8px">Pair again</span></div>''', "0")

# B1 pairing
empty = card(f'''<div style="padding:22px 18px;display:flex;flex-direction:column;align-items:center;gap:12px;text-align:center">{tile(52)}
<span style="font-size:20px;font-weight:700">No agents yet</span>
<span style="font-size:15px;line-height:1.45;color:{MUTED}">Pair Claude Code or another agent on your computer. It never gets your key, and every call asks you first.</span>
<span style="align-self:stretch;text-align:left">{mono("keyala-agent pair --vendor gemini")}</span>
<span style="align-self:stretch;display:flex">{btn("Enter connection code")}</span></div>''', "0")
sB1a = phone(tab_screen("Apps", APPSEG + empty, "Apps"))

boxes = "".join(f'<span style="width:33px;height:48px;border-radius:10px;background:{PANEL};border:1px solid {ACC if i < 8 else LINE};display:flex;align-items:center;'
                f'justify-content:center;font:700 22px ui-monospace,Menlo,monospace">{ch}</span>' for i, ch in enumerate("7Q4M2XKD"))
nextsteps = card("".join(
    f'<div style="display:flex;gap:12px;align-items:flex-start;padding:11px 14px;{"" if i == 2 else "border-bottom:1px solid #2F2C28;"}">'
    f'<span style="width:22px;height:22px;border-radius:11px;background:#2E3B33;color:{ACC};font-size:12px;font-weight:700;display:flex;align-items:center;justify-content:center;flex:none">{i+1}</span>'
    f'<span style="font-size:15px;line-height:1.4">{t}</span></div>'
    for i, t in enumerate(["You check who it is and where data goes.", "Your computer shows the account and key. Press Enter there to save.", "Each call waits for you on this phone."])), "0")
sB1b = phone(nav_sheet("Pair agent", f'''<div style="font-size:15px;color:{MUTED};line-height:1.45">Enter the code shown by <span style="font-family:ui-monospace,Menlo,monospace;color:{TEXT}">keyala-agent pair</span> on your computer.</div>
<div style="display:flex;align-items:center;gap:5px"><span style="font:700 20px ui-monospace,Menlo,monospace;color:{MUTED};width:38px">KY-</span>{boxes}</div>
{note("Code expires in 9:41. Letters aren’t case-sensitive.", icon="clock")}{section("WHAT HAPPENS NEXT")}{nextsteps}''',
                      left="Cancel", right="", bottom=row1(btn("Continue"))))

def prow(icon_html, label, value, sub, last=False):
    return (f'<div style="display:flex;gap:12px;align-items:center;padding:12px 14px;{"" if last else "border-bottom:1px solid #2F2C28;"}">{icon_html}'
            f'<span style="flex:1;display:flex;flex-direction:column;gap:2px"><span style="font-size:12px;font-weight:600;color:{MUTED};letter-spacing:.04em">{label}</span>'
            f'<span style="font-size:16px;font-weight:600">{value}</span><span style="font-size:13px;color:{MUTED}">{sub}</span></span></div>')
def icbox(icon): return f'<span style="width:34px;height:34px;border-radius:10px;background:#2A2824;display:flex;align-items:center;justify-content:center;flex:none">{svg(I[icon], 18, ACC, 2)}</span>'
passport = card(prow(icbox("term"), "WHO", "Claude Code on a computer", "Name comes from the computer, not verified") +
                prow(f'<span style="width:34px;height:34px;display:flex;align-items:center;justify-content:center;flex:none">{gem(30)}</span>', "WHERE DATA GOES", "Google Gemini", "Key: Personal Gemini ··1234") +
                prow(icbox("hand"), "EACH CALL", "Asks you first", "Widen to next calls or a budget on a request") +
                prow(icbox("clock"), "HOW LONG", "24 hours", "Ends Dec 13, 14:05. No renewal.", last=True), "0")
sB1c = phone(nav_sheet("Review connection", agent_head("") + passport, left="Cancel", right="",
                       bottom=row1(btn("Connect for 24 hours")) + row1(btn("Deny connection", "danger"))))
toastB = (f'<div style="position:absolute;top:58px;left:16px;right:16px;display:flex;align-items:center;gap:10px;background:#2E3B33;'
          f'color:{TEXT};border-radius:16px;padding:11px 14px;box-shadow:0 6px 18px rgba(0,0,0,.4)">{svg(I["check"], 18, ACC, 2.4)}'
          f'<span style="display:flex;flex-direction:column;gap:1px"><span style="font-size:15px;font-weight:600">Connected Claude Code</span>'
          f'<span style="font-size:13px;color:{MUTED}">Press Enter on your computer to save</span></span></div>')
sB1d = phone(tab_screen("Apps", APPSEG + b_session(), "Apps", toastB))

bB1 = ("B 配對", "方案 B · Agents 分頁 · ① 配對", "Agent 有自己的分頁，配對後是一張看得到時間的連線卡",
       "Apps 頁加 Apps｜Agents 分段。Agent 的狀態（剩多久、範圍、花費）直接畫在卡上，不必點進去。配對時只能「每次都問」。",
       [(sB1a, "①", "Agents 分段的空狀態", "第一次就教怎麼配對：電腦指令可複製，下面一顆「Enter connection code」。Apps 分段維持原本的 App 清單，App 與 Agent 不混在一起。"),
        (sB1b, "②", "8 格配對碼", "8 格分開輸入，比一條長欄位好核對；貼上整段 KY-… 自動拆格。下方先說清楚接下來三步，包含「電腦上要按 Enter」。"),
        (sB1c, "③", "連線護照", "用四列回答：誰（self-reported）、資料去哪、每次怎麼批、多久。主按鈕直接寫「Connect for 24 hours」，讓時限出現在按下去的那一刻。"),
        (sB1d, "④", "連線卡", "toast 提醒回電腦按 Enter。卡片上是 24 小時進度條與三格數字（範圍／次數／花費），進度條隨時間縮短。")])

# B2 approve
req_rowB = (f'<div style="display:flex;gap:12px;padding:12px 14px">{tile()}<span style="flex:1;display:flex;flex-direction:column;gap:4px;min-width:0">'
            f'<span style="font-size:17px;font-weight:600">Claude Code</span>'
            f'<span style="font-size:14px;line-height:1.4;color:{MUTED};display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden">{PROMPT}</span>'
            f'<span style="display:flex;align-items:center;gap:6px;font-size:13px;color:{MUTED}">{badge()}{gem(14)}gemini-3.6-flash</span></span>'
            f'<span style="display:flex;flex-direction:column;align-items:flex-end;gap:4px"><span style="font-size:17px;font-weight:600">$0.07</span>{pill("Pending", "#2A1C05", WARN)}</span></div>')
sB2a = phone(tab_screen("Inbox", card(req_rowB, "0"), "Inbox", push))

def b_review(scope, extra_row="", allow="Allow once"):
    bottom = (f'<span style="font-size:13px;font-weight:600;color:{MUTED};letter-spacing:.04em">ALLOW</span>' + seg(["Once", "Next calls", "Budget"], scope)
              + extra_row + row1(btn("Deny", "danger") + btn(allow)))
    return phone(nav_sheet("Review request", mini_head() + amount() + content_card(4), bottom=bottom))
stepB = (f'<div style="display:flex;align-items:center;gap:12px;height:44px"><span style="flex:1;display:flex;flex-direction:column;gap:1px">'
         f'<span style="font-size:17px">5 calls</span><span style="font-size:13px;color:{MUTED}">This one + the next 4</span></span>'
         f'<span style="display:flex;background:#33302B;border-radius:9px">'
         f'<button type="button" aria-label="Fewer" style="width:46px;height:34px;border:0;background:none;display:flex;align-items:center;justify-content:center">{svg(I["minus"], 16, TEXT, 2.4)}</button>'
         f'<button type="button" aria-label="More" style="width:46px;height:34px;border:0;border-left:1px solid #4A463F;background:none;display:flex;align-items:center;justify-content:center">{svg(I["plus"], 16, TEXT, 2.4)}</button></span></div>')
sB2b = b_review("Once")
sB2c = b_review("Next calls", stepB, "Allow 5 calls")

def callrow(time, amount_, st, stc, stbg, last=False):
    return (f'<div style="display:flex;align-items:center;gap:10px;min-height:50px;margin:0 14px;{"" if last else "border-bottom:1px solid #2F2C28;"}">'
            f'<span style="font-size:15px;font-variant-numeric:tabular-nums;width:46px">{time}</span>'
            f'<span style="flex:1;font-size:13px;color:{MUTED}">gemini-3.6-flash</span>'
            f'<span style="font-size:15px;font-weight:600;font-variant-numeric:tabular-nums">{amount_}</span>{pill(st, stc, stbg)}</div>')
calls = card(callrow("14:12", "$0.038", "Auto", ACC, "#22352A") + callrow("14:06", "$0.041", "Done", ACC, "#22352A") +
             callrow("13:41", "≤ $0.07", "Uncertain", "#2A1C05", WARN) + callrow("13:20", "—", "Denied", TEXT, "#3A3732", True))
sB2d = phone(push_page("Claude Code", b_session("Ends in 23 h", .96, "Next calls", "3", "$0.08", ("Next calls · 2 of 5 left", .4)) + section("CALLS") + calls +
                       note("Uncertain: Gemini may have run and charged it. Keyala won’t retry.", WARN, "warn"), "Agents", "Apps"))

bB2 = ("B 請求批准", "方案 B · Agents 分頁 · ② 請求批准", "範圍直接在審核頁選，按鈕寫出這一下會放行多少",
       "不另開 Access 表單：Once／Next calls／Budget 分段放在 Allow 正上方。選了什麼，主按鈕就照著改字（Allow once → Allow 5 calls → Allow up to $1.00）。沒有 Trust。",
       [(sB2a, "①", "推播不含內容，Inbox 顯示前兩行", "推播只寫「Open Keyala to review a request」。進 App 後，Inbox 列直接顯示 prompt 前兩行，不用點開就知道它想做什麼。"),
        (sB2b, "②", "Review request：預設 Once", "頂部一行講完身分與去向。分段預設 Once，一次一按。Agent 請求不提供滑動放行。"),
        (sB2c, "③", "選 Next calls", "分段下方展開步進器，副標寫「This one + the next 4」，按鈕變「Allow 5 calls」。選 Budget 時同位置改成金額欄，按鈕變「Allow up to $1.00」。"),
        (sB2d, "④", "連線卡上看用量", "從 Agents 卡點進去：時間條、範圍用量條（2 of 5 left）、每筆呼叫的狀態。用完自動回到逐次審核。")])

# B3 manage
sB3a = phone(tab_screen("Apps", APPSEG + b_session("Ends in 23 h", .96, "Next calls", "1", "$0.04", ("Next calls · 4 of 5 left", .8)) + section("ENDED") + B_ENDED, "Apps", fab()))

hero = card(f'''<div style="padding:14px;display:flex;flex-direction:column;gap:8px"><span style="display:flex;align-items:baseline;justify-content:space-between">
<span style="font-size:28px;font-weight:700;font-variant-numeric:tabular-nums">23 h left</span><span style="font-size:13px;color:{MUTED}">Ends Dec 13, 14:05</span></span>{bar(.96, h=8)}</div>''', "0")
conn = card(kv("Provider", f"{gem()}Google Gemini") + kv("Key", f'Personal Gemini ··1234 {svg(I["lock"], 14, MUTED, 2)}', last=True))
def access_card(scope, inner):
    return card(f'<div style="padding:14px;display:flex;flex-direction:column;gap:12px"><span style="font-size:17px;font-weight:600">Access</span>'
                f'{seg(["Once", "Next calls", "Budget"], scope)}{inner}</div>', "0")
acc_calls = (f'<div style="display:flex;flex-direction:column;gap:6px"><span style="display:flex;justify-content:space-between;font-size:15px">'
             f'<span>4 of 5 calls left</span><span style="color:{MUTED}">$0.04 spent</span></span>{bar(.8)}</div>')
sB3b = phone(push_page("Claude Code", hero + conn + note("This connection keeps its key. To use another key, pair again.") +
                       access_card("Next calls", acc_calls) + row1(btn("Disconnect", "danger")), "Agents", "Apps"))
budget_field = (f'<div style="display:flex;align-items:center;gap:10px;height:50px;border-radius:12px;border:1px solid {ACC};padding:0 14px">'
                f'<span style="font-size:15px;color:{MUTED}">US$</span><span style="flex:1;font-size:22px;font-weight:600;font-variant-numeric:tabular-nums">1.00</span>'
                f'<span style="font-size:13px;color:{MUTED}">max</span></div>'
                f'<div style="display:flex;flex-direction:column;gap:6px"><span style="display:flex;justify-content:space-between;font-size:15px"><span>$0.04 of $1.00 used</span>'
                f'<span style="color:{MUTED}">ends with connection</span></span>{bar(.04)}</div>' + row1(btn("Save access")))
sB3c = phone(push_page("Claude Code", hero + conn + access_card("Budget", budget_field), "Agents", "Apps"))
receipt = card(kv("Connected", "Dec 10, 09:12") + kv("Ended", "Dec 11, 09:12") + kv("Calls", "11 · 1 uncertain") + kv("Spent", "$0.31", last=True))
sB3d = phone(push_page("Claude Code", card(f'<div style="padding:14px;display:flex;flex-direction:column;gap:8px"><span style="font-size:28px;font-weight:700;color:{MUTED}">Ended</span>{bar(0, MUTED, 8)}</div>', "0")
                       + receipt + card(f'<div style="display:flex;flex-direction:column;gap:8px;padding:14px"><span style="font-size:15px;font-weight:600">Connect again</span>'
                                        f'{mono("keyala-agent pair --vendor gemini")}<span style="font-size:13px;color:{MUTED}">History stays. A new connection gets a new code.</span></div>', "0")
                       + row1(btn("Remove from list", "danger")), "Agents", "Apps"))

bB3 = ("B 連線管理", "方案 B · Agents 分頁 · ③ 連線管理", "一張卡看完時間與用量，詳情頁上直接改範圍",
       "連線詳情是一般推入頁（不是 sheet），上面是剩餘時間，下面是 Access 分段。Key 帶鎖、沒有 Change key；到期就是結束。",
       [(sB3a, "①", "Agents 清單", "進行中的卡有時間條與範圍用量條；已結束的收進「ENDED」，半透明，右側「Pair again」。"),
        (sB3b, "②", "連線詳情", "大字「23 h left」。Key 帶鎖（伺服器回 409 agent_grant_key），換 Key 要重新配對。Access 分段＋用量條，Disconnect 沿用撤銷。"),
        (sB3c, "③", "改成 Budget", "同一張卡切到 Budget：金額欄＋已用多少，按「Save access」才生效。三個選項之外沒有 Trust。"),
        (sB3d, "④", "已結束", "像收據：連線時間、次數（含 uncertain）、花費。下方可複製重新配對的指令；「Remove from list」等同撤銷。")])

# ======================================================================
# Variant C: Session — 24 h connection pinned in Inbox, 3-step pairing, Allow menu
# ======================================================================
def steps(n):
    out = []
    for i, nm in enumerate(["Code", "Check", "Save"]):
        on, done = i == n, i < n
        c = ACC if on or done else MUTED
        dot = (f'<span style="width:22px;height:22px;border-radius:11px;display:flex;align-items:center;justify-content:center;font-size:12px;font-weight:700;flex:none;'
               + (f'background:{ACC};color:{ACC_INK}">' if on else f'background:#2E3B33;color:{ACC}">' if done else f'border:1.5px solid #6B665F;color:{MUTED};box-sizing:border-box">')
               + (svg(I["check"], 12, ACC, 3) if done else str(i + 1)) + '</span>')
        out.append(f'<span style="display:flex;align-items:center;gap:6px;font-size:13px;font-weight:600;color:{c}">{dot}{nm}</span>')
    line = '<span style="flex:1;height:1.5px;background:#3A3732"></span>'
    return f'<div style="display:flex;align-items:center;gap:8px">{line.join(out)}</div>'

def banner(state="Asks each time", ring_frac=.999, label="24h", waiting=False):
    w = f'<span style="font-size:12px;font-weight:700;color:#2A1C05;background:{WARN};border-radius:10px;padding:3px 8px">1 waiting</span>' if waiting else svg(I["chev"], 16, MUTED, 2.2)
    return (f'<div style="display:flex;align-items:center;gap:12px;background:#22352A;border:1px solid #2E4A38;border-radius:18px;padding:12px 14px">{ring(ring_frac, label, 42)}'
            f'<span style="flex:1;display:flex;flex-direction:column;gap:2px"><span style="font-size:12px;font-weight:700;color:{ACC};letter-spacing:.04em">AGENT SESSION</span>'
            f'<span style="font-size:16px;font-weight:600">Claude Code → Gemini</span><span style="font-size:13px;color:{MUTED}">{state}</span></span>{w}</div>')
LIGHT["#2E4A38"] = "#CFE3D5"

# C1 pairing
sC1a = phone(nav_sheet("Pair an agent", steps(0) + f'''<div style="font-size:22px;font-weight:700;line-height:1.3;margin-top:6px">Enter the code from your computer</div>
<input value="KY-7Q4M2XKD" aria-label="Connection code" style="height:60px;border-radius:14px;border:1.5px solid {ACC};background:{PANEL};color:{TEXT};font:700 26px ui-monospace,Menlo,monospace;letter-spacing:.1em;padding:0 16px;box-sizing:border-box;text-align:center">
{note("Run <span style='font-family:ui-monospace,Menlo,monospace'>keyala-agent pair</span> on your computer to get a code. It expires in 10 minutes.")}''',
                       left="Cancel", right="", bottom=row1(btn("Next"))))
chip = lambda t: f'<span style="display:inline-flex;align-items:center;gap:5px;vertical-align:baseline;background:#2E3B33;color:{ACC};border-radius:8px;padding:0 7px;white-space:nowrap">{t}</span>'
sC1b = phone(nav_sheet("Pair an agent", steps(1) + f'''<div style="display:flex;align-items:center;gap:10px;margin-top:4px">{tile(44)}{badge()}{selftag()}</div>
<div style="font-size:21px;font-weight:700;line-height:1.55">{chip("Claude Code")} wants to send requests to {chip(gem(16) + " Google Gemini")} with your key for {chip("24 hours")}.</div>''' +
                       card(kv("Key", "Personal Gemini ··1234", chevron=True) + kv("Each call", "Asks you first") + kv("Ends", "Dec 13, 14:05", last=True)) +
                       note("The name is reported by the computer. Keyala doesn’t verify it."),
                       left="Back", right="", bottom=row1(btn("Connect")) + row1(btn("Deny connection", "danger"))))
mini_term = (f'<div style="background:#0E0F0E;border-radius:14px;padding:14px;font:13px/1.7 ui-monospace,Menlo,monospace;color:#D8E0D8;white-space:pre">'
             f'<span style="color:#8CC29F">Connected.</span> Check before saving:\n  Account  j•••@g•••.com\n  Vendor   Google Gemini\n  Key      Personal Gemini ··1234\n'
             f'Save to Keychain? [Enter = yes]</div>')
sC1c = phone(nav_sheet("Pair an agent", steps(2) + f'<div style="font-size:22px;font-weight:700;line-height:1.3;margin-top:6px">Finish on your computer</div>'
                       f'<div style="font-size:15px;line-height:1.5;color:{MUTED}">Your computer now shows this. If it matches, press Enter there.</div>' + mini_term +
                       card(kv("Account", "j•••@g•••.com") + kv("Key", "Personal Gemini ··1234", last=True)) +
                       note("If the account or key looks wrong, press Ctrl-C on the computer and disconnect here.", WARN, "warn"),
                       left="", right="", bottom=row1(btn("Done"))))
emptyC = card(f'<div style="padding:26px 18px;display:flex;flex-direction:column;align-items:center;gap:8px;text-align:center">{svg(I["inbox"], 30, MUTED, 1.8)}'
              f'<span style="font-size:17px;font-weight:600">No requests yet</span><span style="font-size:14px;color:{MUTED}">When Claude Code calls Gemini, it waits here for you.</span></div>', "0")
sC1d = phone(tab_screen("Inbox", banner() + emptyC, "Inbox"))

bC1 = ("C 配對", "方案 C · 工作階段 · ① 配對", "配對三步驟：輸入、看清楚、回電腦對照",
       "把 24 小時連線當成一段「工作階段」，固定在 Inbox 頂端。配對拆三步，第三步把電腦上的畫面複製到手機，讓人對照帳號與 Key。",
       [(sC1a, "①", "Code", "全畫面、單一欄位、置中大字。步驟條告訴使用者總共三步。也接受深連結 keyala://connect/KY-…，直接跳到第二步。"),
        (sC1b, "②", "Check：一句話講完", "「Claude Code 想用你的 Key 把請求送到 Google Gemini，24 小時」—四個關鍵詞做成標籤。下方列出 Key、每次詢問、結束時間。名稱自報、不驗證。"),
        (sC1c, "③", "Save：在手機上對照電腦", "手機重現終端機上的回顯（遮罩帳號、vendor、Key），請使用者對照後在電腦按 Enter。手機不知道 Enter 有沒有按，所以只放「Done」，不假裝在等。"),
        (sC1d, "④", "Inbox 頂端的工作階段", "連線後 Inbox 頂端出現工作階段條：倒數圓環＋目前範圍。它是 Agent 的入口，請求還是排在下面的 Inbox。")])

# C2 approve
req_rowC = app_row(tile(), "Claude Code", f"{gem()}gemini-3.6-flash · now", f'<span style="display:flex;flex-direction:column;align-items:flex-end;gap:2px"><span style="font-size:17px;font-weight:600">$0.07</span><span style="font-size:12px;color:{WARN}">Pending</span></span>', badge())
sC2a = phone(tab_screen("Inbox", banner(waiting=True) + section("WAITING") + card(req_rowC), "Inbox", push))
ticket = card(f'<div style="padding:16px 14px;display:flex;flex-direction:column;gap:14px">{mini_head()}'
              f'<div style="border-top:1px dashed #4A463F"></div>{amount()}</div>', "0")
sC2b = phone(nav_sheet("Review request", ticket + content_card(5) + note("Agent calls never go out without you. Fixed caps: 32 KB, US$0.50 a call, 20 calls in 10 min."),
                       bottom=row1(btn("Deny", "danger") + split_btn("Allow once"))))
menuC = menu([("Allow once", "This call only", True), ("Allow next 5 calls", "Includes this one", False),
              ("Allow up to $1.00", "Until the session ends", False), "-", ("Choose number or amount…", "", False)],
             "right:20px;bottom:104px")
sC2c = phone(nav_sheet("Review request", ticket + content_card(5),
                       bottom=row1(btn("Deny", "danger") + split_btn("Allow once"))) + menuC)

def tl(time, title, sub, dot=ACC, right="", last=False):
    line = f'<span style="position:absolute;left:5px;top:0;{"height:20px" if last else "bottom:0"};width:2px;background:#3A3732"></span>'
    return (f'<div style="display:flex;gap:10px;margin:0 14px"><span style="width:42px;font-size:13px;color:{MUTED};padding-top:12px;font-variant-numeric:tabular-nums;flex:none">{time}</span>'
            f'<span style="position:relative;width:12px;flex:none">{line}<span style="position:absolute;left:0;top:14px;width:12px;height:12px;border-radius:6px;background:{dot}"></span></span>'
            f'<span style="flex:1;display:flex;flex-direction:column;gap:2px;padding:9px 0"><span style="font-size:15px;font-weight:600">{title}</span>'
            f'<span style="font-size:13px;color:{MUTED}">{sub}</span></span><span style="padding-top:9px">{right}</span></div>')
timeline = card(tl("14:12", "$0.038 · Auto", "3 of 5 left", right=pill("Done", ACC, "#22352A")) +
                tl("14:06", "$0.041 · Allowed next 5", "gemini-3.6-flash", right=pill("Done", ACC, "#22352A")) +
                tl("13:41", "≤ $0.07", "Gemini may have charged it", WARN, pill("Uncertain", "#2A1C05", WARN)) +
                tl("13:20", "Denied", "gemini-3.6-flash", "#6B665F") +
                tl("13:05", "Session started", "Asks each time", "#6B665F", last=True), "6px 0")
sC2d = phone(push_page("Session", banner("Next calls · 3 left", .96, "23h") + seg(["Activity", "Settings"], "Activity") + timeline, "Inbox", "Inbox"))

bC2 = ("C 請求批准", "方案 C · 工作階段 · ② 請求批准", "預設只放行這一次；更大的範圍收在 Allow 旁的選單",
       "一顆分裂按鈕：左邊「Allow once」，右邊箭頭打開選單（Next 5 calls／Up to $1.00／自訂）。常用路徑一按完成，放寬範圍要多一步。沒有 Trust。",
       [(sC2a, "①", "推播＋工作階段條提示", "推播不含內容。Inbox 頂端的工作階段條顯示「1 waiting」，下面「WAITING」區塊放待審請求。"),
        (sC2b, "②", "票券式審核", "上半是身分、去向、金額，虛線分隔；下半是完整內容。固定上限寫在內容下方。主按鈕「Allow once」。"),
        (sC2c, "③", "Allow 選單", "按箭頭展開系統選單：Allow once／Allow next 5 calls（含這次）／Allow up to $1.00（到工作階段結束）／Choose number or amount…。數字可在「Choose」裡改。"),
        (sC2d, "④", "工作階段時間軸", "點工作階段條進入：每次批准、自動放行、uncertain、拒絕都按時間排在一條線上，最上面是剩餘次數。")])

# C3 manage
sess_row = app_row(ring(.96, "23h", 40), "Claude Code", f"{gem()}Gemini · Next calls · 4 left", spend("$0.04"))
ended_row = app_row(ring(0, "", 40, MUTED), "Claude Code", f"Ended Dec 11 · $0.31", f'<span style="font-size:13px;font-weight:700;color:{WARN}">Pair again</span>')
sC3a = phone(tab_screen("Apps", section("AGENT SESSIONS") + card(sess_row) + section("APPS") + card(STORY) + section("ENDED") + card(f'<div style="opacity:.7">{ended_row}</div>'), "Apps", fab()))
settings = card(kv("Provider", f"{gem()}Google Gemini") + kv("Key", f'Personal Gemini ··1234 {svg(I["lock"], 14, MUTED, 2)}') +
                kv("Access", f'Next calls · 4 left {svg(I["down"], 12, TEXT, 2.4)}') + kv("Spent", "$0.04 · 1 call", last=True))
c_set_body = (banner("Ends Dec 13, 14:05", .96, "23h") + seg(["Activity", "Settings"], "Settings") + settings +
              note("A session keeps its key. To use another key, pair again."))
sC3b = phone(push_page("Session", c_set_body + row1(btn("End session now", "danger")), "Apps", "Apps"))
menuC3 = menu([("Ask each time", "", False), ("Next calls…", "4 left", True), ("Budget…", "Total in US$", False)], "right:20px;top:470px")
sC3c = phone(push_page("Session", c_set_body, "Apps", "Apps") + menuC3)
rc = lambda l, v: f'<div style="display:flex;justify-content:space-between;font-size:15px;padding:5px 0"><span style="color:{MUTED}">{l}</span><span style="font-variant-numeric:tabular-nums">{v}</span></div>'
receiptC = card(f'''<div style="padding:18px 16px;display:flex;flex-direction:column;gap:4px">
<span style="font-size:12px;font-weight:700;color:{MUTED};letter-spacing:.06em">SESSION ENDED</span>
<span style="font-size:34px;font-weight:700;font-variant-numeric:tabular-nums">$0.31</span><span style="font-size:13px;color:{MUTED};margin-bottom:8px">11 calls to Google Gemini</span>
<div style="border-top:1px dashed #4A463F;margin:4px 0"></div>{rc("Started", "Dec 10, 09:12")}{rc("Ended", "Dec 11, 09:12")}{rc("Auto-allowed", "6")}{rc("Uncertain", "1")}{rc("Key", "Personal Gemini ··1234")}</div>''', "0")
sC3d = phone(push_page("Session", receiptC + card(f'<div style="display:flex;flex-direction:column;gap:8px;padding:14px"><span style="font-size:15px;font-weight:600">Start a new session</span>'
                                                  f'{mono("keyala-agent pair --vendor gemini")}</div>', "0") + row1(btn("Remove from list", "danger")), "Apps", "Apps"))

bC3 = ("C 連線管理", "方案 C · 工作階段 · ③ 連線管理", "Apps 裡獨立的「Agent sessions」區塊，結束後留一張收據",
       "工作階段頁分 Activity／Settings。Settings 裡 Key 帶鎖，Access 用跟審核一樣的選單改。到期就是結束，留下收據。",
       [(sC3a, "①", "Apps 分區", "AGENT SESSIONS 在最上面，用倒數圓環取代 App 圖示；APPS 不變；ENDED 收在最下面、淡化、可「Pair again」。"),
        (sC3b, "②", "Settings 分頁", "Provider、帶鎖的 Key（409 agent_grant_key）、Access、花費。撤銷改叫「End session now」，跟「工作階段」的說法一致。"),
        (sC3c, "③", "Access 選單", "點 Access 打開跟審核頁同款選單：Ask each time／Next calls…／Budget…。三個選項之外沒有 Trust。"),
        (sC3d, "④", "收據", "總花費大字、次數、自動放行與 uncertain 數量、用過的 Key。下方複製指令開新工作階段；Remove from list 等同撤銷。")])

# ======================================================================
# Write: every variant × flow in dark and light
# ======================================================================
A_EYEBROW = {"b1": "方案 A · 沿用現有畫面 · ① 配對", "b2": "方案 A · 沿用現有畫面 · ② 請求批准", "b3": "方案 A · 沿用現有畫面 · ③ 連線管理"}
b1 = (b1[0], A_EYEBROW["b1"], *b1[2:]); b2 = (b2[0], A_EYEBROW["b2"], *b2[2:]); b3 = (b3[0], A_EYEBROW["b3"], *b3[2:])
VARIANTS = [("A", [("Main", "KfaPairLight", b1, "① 配對"), ("KfaApprove", "KfaApproveLight", b2, "② 請求批准"), ("KfaGrants", "KfaGrantsLight", b3, "③ 連線管理")]),
            ("B", [("BPair", "BPairLight", bB1, "① 配對"), ("BApprove", "BApproveLight", bB2, "② 請求批准"), ("BGrants", "BGrantsLight", bB3, "③ 連線管理")]),
            ("C", [("CPair", "CPairLight", bC1, "① 配對"), ("CApprove", "CApproveLight", bC2, "② 請求批准"), ("CGrants", "CGrantsLight", bC3, "③ 連線管理")])]
P.mkdir(parents=True, exist_ok=True)
W, H, GAP, VGAP = 1764, 1220, 120, 480
boards, order = {}, []
for vi, (v, flows) in enumerate(VARIANTS):
    for fi, (dark_name, light_name, args, ttl) in enumerate(flows):
        for mi, (name, mode, tag) in enumerate([(dark_name, "dark", "夜"), (light_name, "light", "日")]):
            fn = f"{name}.dc.html"
            (P / fn).write_text(board(*args, mode=mode))
            boards[fn] = {"x": (vi * 2 + mi) * (W + GAP) + vi * VGAP, "y": fi * (H + GAP), "w": W, "h": H, "title": f"{v}{ttl} · {tag}"}
            order.append(fn)
idx = {"v": 3, "createdOnFiles": {"v": 1, "at": datetime.datetime.utcnow().strftime("%Y-%m-%dT%H:%M:%SZ")},
       "title": "KFA 手機版 UI", "launch": {"view": "canvas"}, "pages": [], "boards": boards, "order": order, "notes": {}, "designSystems": []}
(P / "canvas.json").write_text(json.dumps(idx, ensure_ascii=False, indent=1))
print("wrote", len(boards), "boards")
