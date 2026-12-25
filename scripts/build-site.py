#!/usr/bin/env python3
"""Builds the Verilume website in docs/ (served by GitHub Pages).

    python scripts/build-site.py [--shots target/shots] [--no-images]

Writes docs/index.html (English) and docs/<lang>/ for the other seven languages (ru and uz
here, zh, es, pt, de and tr in site_<lang>.py), the guides (site_guides.py), sitemap.xml and
404.html. Unless
--no-images is given it also converts the app screenshots (made with
`verilume --screenshots target/shots testdata/random-lines-10g.txt`) to WebP and draws the
logo, favicons, the social preview image and the app icons in assets/ (verilume.ico for the
exe and installer, icon-256.png for the window). Needs Pillow; fonts from Windows if available.
"""

import argparse
import html
import json
import os
import re
import sys
from pathlib import Path

# Importing the guides would leave a __pycache__ folder in scripts/.
sys.dont_write_bytecode = True
from site_guides import GUIDES, LABELS as GUIDE_LABELS  # noqa: E402
from site_keymap import KEYMAP  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"
BASE = "https://guangzhuwu.github.io/Verilume/"
REPO = "https://github.com/guangzhuwu/Verilume"
UPSTREAM = "https://github.com/Erkinbek/bigtext"
RELEASES = REPO + "/releases/latest"
VERSION = "0.27.0"
# When the demo animation (docs/img/demo.mp4) was last recorded.
DEMO_DATE = "2026-12-23"


def last_release_date():
    """Date of the newest numbered CHANGELOG heading: the site's text changes with releases."""
    text = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    m = re.search(r"^## \d+\.\d+\.\d+ — (\d{4}-\d{2}-\d{2})$", text, re.M)
    if not m:
        sys.exit("CHANGELOG.md has no '## X.Y.Z — YYYY-MM-DD' heading")
    return m.group(1)


# sitemap lastmod and dateModified: a fixed date here stayed at 2026-10-24 for weeks of changes.
UPDATED = last_release_date()
LANGS = ["en", "ru", "uz"]
LOCALE = {"en": "en_US", "ru": "ru_RU", "uz": "uz_UZ"}
LANG_NAME = {"en": "English", "ru": "Русский", "uz": "O'zbekcha"}
SHOTS = ["hero", "search", "compare", "hex", "json"]
# Also written as PNG to docs/img/appstream/ for the AppStream metainfo's screenshots.
APPSTREAM_SHOTS = ["hero", "search", "json", "compare"]

# Logo: a teal-and-amber "V" whose rising right arm reads as a check, with a small
# white light point at the vertex, on a rounded ink tile (shared by the SVG and PNGs).
LOGO_BG = "#0b1626"
LOGO_TEAL = "#2dd4bf"
LOGO_AMBER = "#f59e0b"
LOGO_DOT = "#f8fafc"
# (x1, y1, x2, y2, width, colour) on a 512 grid.
LOGO_STROKES = [
    (166, 154, 256, 354, 60, LOGO_TEAL),
    (256, 354, 366, 120, 60, LOGO_AMBER),
]
LOGO_DOT_AT = (256, 354, 12)
ICON_SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def url(lang):
    return BASE if lang == "en" else f"{BASE}{lang}/"


# --- Text ----------------------------------------------------------------------------------

T = {}

# The other languages, one module each (scripts/site_zh.py and so on) with the texts, the guides
# and their labels, in the order of the program's own language menu.
import site_de, site_es, site_pt, site_tr, site_zh  # noqa: E402
import site_v_de, site_v_en, site_v_es, site_v_pt, site_v_ru, site_v_tr, site_v_uz, site_v_zh  # noqa: E402

for _m in (site_zh, site_es, site_pt, site_de, site_tr):
    LANGS.append(_m.CODE)
    LOCALE[_m.CODE] = _m.LOCALE
    LANG_NAME[_m.CODE] = _m.NAME
    T[_m.CODE] = _m.T
    GUIDES[_m.CODE] = _m.GUIDES
    GUIDE_LABELS[_m.CODE] = _m.LABELS

# Verilume product copy: independent of the upstream editor-centric homepage.
for _code, _m in {
    "en": site_v_en, "ru": site_v_ru, "uz": site_v_uz, "zh": site_v_zh,
    "es": site_v_es, "pt": site_v_pt, "de": site_v_de, "tr": site_v_tr,
}.items():
    _copy = dict(_m.T)
    # Editor first: source translations stay in workflow order; the page surfaces
    # the full-editor feature first and the huge-file audience first.
    _f = list(_copy["features"])
    _copy["features"] = [_f[5]] + _f[:5] + _f[6:]
    _a = list(_copy["audience"])
    _copy["audience"] = [_a[3], _a[4]] + _a[:3]
    T[_code] = _copy

# The IDEA keymap guide is one page in every language, with tables that do not fit the
# intro/steps/tips shape, so it keeps its own article HTML in site_keymap.py.
for _l in LANGS:
    GUIDES[_l].append(KEYMAP[_l])

# Every language has every text, with lists as long as the English ones.
for _l in LANGS:
    assert set(T[_l]) == set(T["en"]), (_l, set(T["en"]) ^ set(T[_l]))
    for _k, _v in T["en"].items():
        if isinstance(_v, (list, tuple, dict)):
            assert len(T[_l][_k]) == len(_v), (_l, _k)
    assert set(GUIDE_LABELS[_l]) == set(GUIDE_LABELS["en"]), _l
    assert [g["slug"] for g in GUIDES[_l]] == [g["slug"] for g in GUIDES["en"]], _l
    for _g, _ge in zip(GUIDES[_l], GUIDES["en"]):
        assert set(_g) == set(_ge), (_l, _g["slug"])

AUTHOR = "Verilume contributors"
# Add Search Console ownership checks for this site here when it is configured.
GOOGLE_SITE_VERIFICATION = ()
AUTHOR_LINKS = [
    ("GitHub", "https://github.com/guangzhuwu"),
    ("Upstream BigText", UPSTREAM),
]


# --- HTML ----------------------------------------------------------------------------------

def e(s):
    return html.escape(s, quote=True)


def head(lang, t, path_prefix, canonical, noindex=False, alternates=None, og_type="website"):
    """`alternates`: the URL of this page in each language (the home pages when not given)."""
    alternates = alternates or {l: url(l) for l in LANGS}
    og_alt = "".join(f'  <meta property="og:locale:alternate" content="{LOCALE[l]}">\n' for l in LANGS if l != lang)
    if noindex:
        # Error pages: no canonical or language alternates, only a noindex.
        links = '  <meta name="robots" content="noindex">\n'
    else:
        links = f'  <link rel="canonical" href="{canonical}">\n'
        links += "".join(f'  <link rel="alternate" hreflang="{l}" href="{alternates[l]}">\n' for l in LANGS)
        links += f'  <link rel="alternate" hreflang="x-default" href="{alternates["en"]}">\n'
    verify = "".join(f'  <meta name="google-site-verification" content="{v}">\n' for v in GOOGLE_SITE_VERIFICATION)
    return f"""<!doctype html>
<html lang="{lang}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{e(t['title'])}</title>
  <meta name="description" content="{e(t['description'])}">
{links}  <meta name="theme-color" content="#0b0f17">
  <meta name="color-scheme" content="dark light">
  <meta name="author" content="{AUTHOR}">
{verify}  <meta property="og:type" content="{og_type}">
  <meta property="og:site_name" content="Verilume">
  <meta property="og:title" content="{e(t['og_title'])}">
  <meta property="og:description" content="{e(t['description'])}">
  <meta property="og:url" content="{canonical}">
  <meta property="og:image" content="{BASE}img/og-image.png?v={UPDATED}">
  <meta property="og:image:width" content="1280">
  <meta property="og:image:height" content="640">
  <meta property="og:image:alt" content="{e(t['og_title'])}">
  <meta property="og:locale" content="{LOCALE[lang]}">
{og_alt}  <meta name="twitter:card" content="summary_large_image">
  <meta name="twitter:title" content="{e(t['og_title'])}">
  <meta name="twitter:description" content="{e(t['description'])}">
  <meta name="twitter:image" content="{BASE}img/og-image.png?v={UPDATED}">
  <link rel="icon" href="{path_prefix}favicon.ico?v={UPDATED}" sizes="48x48">
  <link rel="icon" href="{path_prefix}img/logo.svg?v={UPDATED}" type="image/svg+xml">
  <link rel="apple-touch-icon" href="{path_prefix}img/apple-touch-icon.png?v={UPDATED}">
  <link rel="manifest" href="{path_prefix}site.webmanifest">
  <link rel="stylesheet" href="{path_prefix}assets/style.css">
"""


def json_ld(lang, t):
    page = url(lang)
    graph = [
        {
            "@type": "SoftwareApplication",
            "@id": BASE + "#app",
            "name": "Verilume",
            "alternateName": "Verilume large file editor",
            "description": t["description"],
            "url": page,
            "inLanguage": lang,
            "applicationCategory": "DeveloperApplication",
            "applicationSubCategory": "Text editor",
            "operatingSystem": "Windows 10, Windows 11, Linux, macOS",
            "softwareVersion": VERSION,
            "downloadUrl": RELEASES,
            "installUrl": RELEASES,
            "license": "https://opensource.org/licenses/MIT",
            "isAccessibleForFree": True,
            "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"},
            "image": BASE + "img/og-image.png",
            "screenshot": [BASE + f"img/{s}.webp" for s in SHOTS],
            "featureList": [f[0] for f in t["features"]],
            "codeRepository": REPO,
            "programmingLanguage": "Rust",
            "author": {"@id": BASE + "#author"},
        },
        {
            "@type": "Organization",
            "@id": BASE + "#author",
            "name": AUTHOR,
            "url": "https://github.com/guangzhuwu",
            "sameAs": [REPO, UPSTREAM],
        },
        {
            "@type": "WebPage",
            "@id": page + "#webpage",
            "url": page,
            "name": t["title"],
            "description": t["description"],
            "inLanguage": lang,
            "dateModified": UPDATED,
            "about": {"@id": BASE + "#app"},
            "primaryImageOfPage": BASE + "img/hero.webp",
            "video": {"@id": BASE + "#demo"},
        },
        {
            "@type": "VideoObject",
            "@id": BASE + "#demo",
            "name": "Verilume: a 50 GB log file",
            "description": t["demo_alt"],
            "thumbnailUrl": BASE + "img/demo-poster.webp",
            "contentUrl": BASE + "img/demo.mp4",
            "uploadDate": DEMO_DATE,
            "duration": "PT28S",
        },
        {
            "@type": "FAQPage",
            "@id": page + "#faq",
            "inLanguage": lang,
            "mainEntity": [
                {"@type": "Question", "name": q, "acceptedAnswer": {"@type": "Answer", "text": a}} for q, a in t["faq"]
            ],
        },
    ]
    data = json.dumps({"@context": "https://schema.org", "@graph": graph}, ensure_ascii=False, indent=1)
    data = data.replace("</", "<\\/")
    return f'  <script type="application/ld+json">\n{data}\n  </script>\n'


def logo_svg_shapes():
    shapes = "".join(
        f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{c}" stroke-width="{w}" stroke-linecap="round"/>'
        for x1, y1, x2, y2, w, c in LOGO_STROKES
    )
    cx, cy, r = LOGO_DOT_AT
    return shapes + f'<circle cx="{cx}" cy="{cy}" r="{r}" fill="{LOGO_DOT}"/>'


def logo_svg_inline(size):
    return (f'<svg width="{size}" height="{size}" viewBox="0 0 512 512" aria-hidden="true" focusable="false">'
            f'<rect width="512" height="512" rx="112" fill="{LOGO_BG}"/>{logo_svg_shapes()}</svg>')


def lang_switch(lang, t, p, suffix=""):
    items = []
    for l in LANGS:
        href = p + ("" if l == "en" else f"{l}/") + suffix
        cur = ' aria-current="true"' if l == lang else ""
        items.append(f'<a href="{href}" hreflang="{l}" lang="{l}"{cur}>{l.upper()}</a>')
    return f'<nav class="langs" aria-label="{e(t["lang_label"])}">{"".join(items)}</nav>'


def header(lang, t, p, home="", suffix=""):
    """Site header; `home` prefixes the section links on pages other than the home page."""
    n = t["nav"]
    links = "".join(f'<a href="{home}#{a}">{e(b)}</a>' for a, b in zip(["features", "performance", "download", "faq"], n))
    return f"""<a class="skip" href="#main">{e(t['skip'])}</a>
<header class="top">
  <div class="wrap bar">
    <a class="brand" href="{p}{'' if lang == 'en' else lang + '/'}">{logo_svg_inline(28)}<span>Verilume</span></a>
    <nav class="links" aria-label="Verilume">{links}<a href="{REPO}">GitHub</a></nav>
    {lang_switch(lang, t, p, suffix)}
  </div>
</header>
"""


def picture(p, name, alt, w=1200, h=800, eager=False):
    load = 'fetchpriority="high" decoding="async"' if eager else 'loading="lazy" decoding="async"'
    return f'<img src="{p}img/{name}.webp?v={UPDATED}" width="{w}" height="{h}" alt="{e(alt)}" {load}>'


def demo_video(p, label):
    """The demo animation (scripts/make-demo.py), muted and looping; with reduced motion asked
    for, it does not play by itself and gets its controls instead."""
    return (f'<video src="{p}img/demo.mp4?v={UPDATED}" poster="{p}img/demo-poster.webp?v={UPDATED}" width="1280" height="720" '
            f'autoplay muted loop playsinline preload="metadata" aria-label="{e(label)}"></video>'
            "<script>if(matchMedia('(prefers-reduced-motion: reduce)').matches)"
            "document.querySelectorAll('video[autoplay]').forEach(v=>{v.removeAttribute('autoplay');v.pause();v.controls=true})"
            "</script>")


def page(lang):
    t = T[lang]
    p = "" if lang == "en" else "../"
    out = [head(lang, t, p, url(lang)), json_ld(lang, t), "</head>\n<body>\n", header(lang, t, p)]
    stats = "".join(f'<li><strong>{e(v)}</strong><span>{e(l)}</span></li>' for v, l in t["stats"])
    out.append(f"""<main id="main">
<section class="hero">
  <div class="wrap">
    <h1>{e(t['h1'])}</h1>
    <p class="sub">{e(t['sub'])}</p>
    <p class="lead">{e(t['lead'])}</p>
    <div class="cta">
      <a class="btn primary" href="#download">{e(t['cta'])}</a>
      <a class="btn" href="{REPO}">{e(t['cta2'])}</a>
    </div>
    <p class="note">{e(t['note'])}</p>
    <figure class="shot hero-shot">{demo_video(p, t['demo_alt'])}</figure>
    <ul class="stats">{stats}</ul>
  </div>
</section>
""")
    who = "".join(f'<article class="card"><h3>{e(a)}</h3><p>{e(b)}</p></article>' for a, b in t["audience"])
    out.append(f"""<section id="who" class="section alt">
  <div class="wrap">
    <h2>{e(t['audience_h2'])}</h2>
    <div class="grid cards">{who}</div>
  </div>
</section>
""")
    cards = "".join(f'<article class="card"><h3>{e(a)}</h3><p>{e(b)}</p></article>' for a, b in t["features"])
    out.append(f"""<section id="features" class="section">
  <div class="wrap">
    <h2>{e(t['features_h2'])}</h2>
    <p class="intro">{e(t['features_intro'])}</p>
    <div class="grid cards">{cards}</div>
  </div>
</section>
""")
    figs = "".join(
        f'<figure class="shot">{picture(p, k, v)}<figcaption>{e(v)}</figcaption></figure>' for k, v in t["gallery"].items()
    )
    out.append(f"""<section id="screenshots" class="section alt">
  <div class="wrap">
    <h2>{e(t['gallery_h2'])}</h2>
    <div class="grid gallery">{figs}</div>
  </div>
</section>
""")
    how = "".join(f'<article class="card"><h3>{e(a)}</h3><p>{e(b)}</p></article>' for a, b in t["how"])
    out.append(f"""<section id="how" class="section">
  <div class="wrap">
    <h2>{e(t['how_h2'])}</h2>
    <p class="intro">{e(t['how_intro'])}</p>
    <div class="grid how">{how}</div>
  </div>
</section>
""")
    rows = "".join(f"<tr><th scope=\"row\">{e(a)}</th><td>{e(b)}</td></tr>" for a, b in t["perf"])
    c1, c2 = t["perf_cols"]
    out.append(f"""<section id="performance" class="section alt">
  <div class="wrap">
    <h2>{e(t['perf_h2'])}</h2>
    <p class="intro">{e(t['perf_intro'])} <a href="{REPO}#performance-context">README</a></p>
    <div class="table"><table>
      <thead><tr><th scope="col">{e(c1)}</th><th scope="col">{e(c2)}</th></tr></thead>
      <tbody>{rows}</tbody>
    </table></div>
  </div>
</section>
""")
    def buttons(items):
        return "".join(
            f'<a class="btn{" primary" if i == 0 else ""}" href="{RELEASES}/download/{f}">'
            f'{e(label)}: <code>{e(f)}</code></a>'
            for i, (label, f) in enumerate(items)
        )

    dl = "".join(
        f'<article class="card dl"><h3>{e(a)}</h3><p>{e(b)}</p><div class="btns">{buttons(items)}</div></article>'
        for a, b, items in t["dl"]
    )
    out.append(f"""<section id="download" class="section">
  <div class="wrap">
    <h2>{e(t['dl_h2'])}</h2>
    <p class="intro">{e(t['dl_intro'])}</p>
    <p class="note">{e(t['dl_pending'])}</p>
    <div class="grid downloads">{dl}</div>
    <p class="all"><a href="{REPO}/releases">{e(t['dl_all'])}</a> · <a href="#privacy">{e(t['privacy'])}</a></p>
    <h3 class="src">{e(t['dl_source'])}</h3>
    <p>{e(t['dl_source_text2'])}</p>
    <pre><code>git clone {REPO}.git
cd Verilume
cargo build --release</code></pre>
  </div>
</section>
""")
    gl = GUIDE_LABELS[lang]
    guides = "".join(f'<a class="card guide" href="guides/{g["slug"]}/"><h3>{e(g.get("card_title", g["h1"]))}</h3><p>{e(g["card"])}</p></a>' for g in GUIDES[lang])
    out.append(f"""<section id="guides" class="section">
  <div class="wrap">
    <h2>{e(gl['guides_h2'])}</h2>
    <p class="intro">{e(gl['guides_intro'])}</p>
    <div class="grid cards">{guides}</div>
  </div>
</section>
""")
    faq = "".join(f"<details><summary>{e(q)}</summary><p>{e(a)}</p></details>" for q, a in t["faq"])
    out.append(f"""<section id="faq" class="section alt">
  <div class="wrap narrow">
    <h2>{e(t['faq_h2'])}</h2>
    <div class="faq">{faq}</div>
  </div>
</section>
""")
    privacy = "".join(f"<li>{e(x)}</li>" for x in t["privacy_items"])
    out.append(f"""<section id="privacy" class="section">
  <div class="wrap narrow">
    <h2>{e(t['privacy'])}</h2>
    <ul>{privacy}</ul>
  </div>
</section>
</main>
""")
    out.append(footer(lang, t, p))
    out.append("</body>\n</html>\n")
    return "".join(out)


def footer(lang, t, p, home="", suffix=""):
    """Site footer; `home` prefixes the link to the privacy section on other pages."""
    links = " · ".join(f'<a href="{h}">{e(n)}</a>' for n, h in AUTHOR_LINKS)
    langs = " · ".join(
        f'<a href="{p}{"" if l == "en" else l + "/"}{suffix}" hreflang="{l}" lang="{l}">{LANG_NAME[l]}</a>' for l in LANGS
    )
    return f"""<footer class="foot">
  <div class="wrap">
    <p>{e(t['made_by'])} <strong>{AUTHOR}</strong> · {links}</p>
    <p><a href="{REPO}">github.com/guangzhuwu/Verilume</a> · <a href="{REPO}/blob/main/LICENSE">{e(t['license'])}</a> · <a href="{home}#privacy">{e(t['privacy'])}</a> · v{VERSION}</p>
    <p>{e(t['credit'])}</p>
    <p class="langs-foot">{langs}</p>
  </div>
</footer>
"""


def guide_url(lang, slug):
    return f"{url(lang)}guides/{slug}/"


def rich(s):
    """Escapes `s` and shows the {{code}} parts as code."""
    return re.sub(r"\{\{(.+?)\}\}", r"<code>\1</code>", e(s))


def guide_page(lang, g):
    t = T[lang]
    gl = GUIDE_LABELS[lang]
    p = "../../" if lang == "en" else "../../../"
    home = p + ("" if lang == "en" else lang + "/")
    suffix = f"guides/{g['slug']}/"
    alternates = {l: guide_url(l, g["slug"]) for l in LANGS}
    tg = dict(t, title=g["title"], description=g["description"], og_title=g["h1"])
    data = {
        "@context": "https://schema.org",
        "@type": "TechArticle",
        "headline": g["h1"],
        "description": g["description"],
        "inLanguage": lang,
        "url": alternates[lang],
        "dateModified": UPDATED,
        "author": {"@type": "Organization", "name": AUTHOR, "url": "https://github.com/guangzhuwu"},
        "about": {"@type": "SoftwareApplication", "name": "Verilume", "url": url(lang),
                  "applicationCategory": "DeveloperApplication", "operatingSystem": "Windows, Linux, macOS",
                  "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"}},
    }
    ld = json.dumps(data, ensure_ascii=False, indent=1).replace("</", "<\\/")
    others = "".join(f'<li><a href="../{o["slug"]}/">{e(o["h1"])}</a></li>' for o in GUIDES[lang] if o["slug"] != g["slug"])
    if "article" in g:
        body = f"""<main id="main" class="section guide-page">
  <article class="wrap narrow">
    <p class="crumb"><a href="{home}">{e(gl['home'])}</a> › <a href="{home}#guides">{e(gl['guides_h2'])}</a></p>
{g['article']}  </article>
</main>
"""
    else:
        intro = "".join(f"<p>{rich(x)}</p>" for x in g["intro"])
        steps = "".join(f"<li><h3>{rich(a)}</h3><p>{rich(b)}</p></li>" for a, b in g["steps"])
        tips = "".join(f"<li>{rich(x)}</li>" for x in g["tips"])
        body = f"""<main id="main" class="section guide-page">
  <article class="wrap narrow">
    <p class="crumb"><a href="{home}">{e(gl['home'])}</a> › <a href="{home}#guides">{e(gl['guides_h2'])}</a></p>
    <h1>{e(g['h1'])}</h1>
    {intro}
    <h2>{e(gl['steps'])}</h2>
    <ol class="steps">{steps}</ol>
    <h2>{e(gl['tips'])}</h2>
    <ul class="tips">{tips}</ul>
    <p class="cta"><a class="btn primary" href="{home}#download">{e(gl['cta'])}</a></p>
    <h2>{e(gl['more'])}</h2>
    <ul class="more">{others}</ul>
  </article>
</main>
"""
    return (head(lang, tg, p, alternates[lang], alternates=alternates, og_type="article")
            + f'  <script type="application/ld+json">\n{ld}\n  </script>\n'
            + "</head>\n<body>\n" + header(lang, t, p, home=home, suffix=suffix) + body
            + footer(lang, t, p, home=home, suffix=suffix) + "</body>\n</html>\n")


def not_found():
    t = T["en"]
    p = "/Verilume/"
    others = " · ".join(f'<a href="{p}{l}/" hreflang="{l}" lang="{l}">{e(T[l]["nf_home"])}</a>' for l in LANGS if l != "en")
    body = f"""<main id="main" class="section">
  <div class="wrap narrow">
    <h1>{e(t['nf_title'])}</h1>
    <p>{e(t['nf_text'])} <a href="{p}">{e(t['nf_home'])}</a></p>
    <p>{others}</p>
  </div>
</main>
"""
    t404 = dict(t, title=t["nf_title"] + " — Verilume")
    return head("en", t404, p, BASE, noindex=True) + "</head>\n<body>\n" + header("en", t, p, home=p) + body + footer("en", t, p, home=p) + "</body>\n</html>\n"


def sitemap():
    alts = "".join(f'\n    <xhtml:link rel="alternate" hreflang="{l}" href="{url(l)}"/>' for l in LANGS)
    alts += f'\n    <xhtml:link rel="alternate" hreflang="x-default" href="{BASE}"/>'
    urls = "".join(
        f"""  <url>
    <loc>{url(l)}</loc>
    <lastmod>{UPDATED}</lastmod>{alts}
  </url>
""" for l in LANGS)
    for g in GUIDES["en"]:
        galts = "".join(f'\n    <xhtml:link rel="alternate" hreflang="{l}" href="{guide_url(l, g["slug"])}"/>' for l in LANGS)
        galts += f'\n    <xhtml:link rel="alternate" hreflang="x-default" href="{guide_url("en", g["slug"])}"/>'
        urls += "".join(f"""  <url>
    <loc>{guide_url(l, g["slug"])}</loc>
    <lastmod>{UPDATED}</lastmod>{galts}
  </url>
""" for l in LANGS)
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">
{urls}</urlset>
"""


def manifest():
    return json.dumps({
        "name": "Verilume",
        "short_name": "Verilume",
        "description": T["en"]["description"],
        "start_url": "/Verilume/",
        "display": "browser",
        "background_color": "#0b0f17",
        "theme_color": "#0b0f17",
        "icons": [
            {"src": f"img/icon-192.png?v={UPDATED}", "sizes": "192x192", "type": "image/png"},
            {"src": f"img/icon-512.png?v={UPDATED}", "sizes": "512x512", "type": "image/png"},
        ],
    }, indent=2) + "\n"


# --- Images --------------------------------------------------------------------------------

def font(names, size):
    from PIL import ImageFont
    for n in names:
        for d in [os.environ.get("WINDIR", "C:/Windows") + "/Fonts", "/usr/share/fonts/truetype/dejavu"]:
            f = Path(d) / n
            if f.exists():
                return ImageFont.truetype(str(f), size)
    return ImageFont.load_default(size)


def draw_logo(size):
    from PIL import Image, ImageDraw
    k = 4  # supersample for smooth edges
    s = size * k / 512
    im = Image.new("RGBA", (size * k, size * k), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle([0, 0, size * k - 1, size * k - 1], radius=112 * s, fill=LOGO_BG)

    def stroke(x1, y1, x2, y2, width, color):
        x1, y1, x2, y2, width = (v * s for v in (x1, y1, x2, y2, width))
        dx, dy = x2 - x1, y2 - y1
        ln = (dx * dx + dy * dy) ** 0.5
        nx, ny = -dy / ln * width / 2, dx / ln * width / 2
        d.polygon(
            [(x1 + nx, y1 + ny), (x2 + nx, y2 + ny), (x2 - nx, y2 - ny), (x1 - nx, y1 - ny)],
            fill=color,
        )
        r = width / 2
        for x, y in ((x1, y1), (x2, y2)):
            d.ellipse([x - r, y - r, x + r, y + r], fill=color)

    # A touch heavier at 16-32 px, where the diagonal strokes lose their edges.
    width_scale = 1.12 if size <= 32 else 1.0
    for x1, y1, x2, y2, w, c in LOGO_STROKES:
        stroke(x1, y1, x2, y2, w * width_scale, c)
    if size >= 24:
        cx, cy, r = LOGO_DOT_AT
        r *= s * width_scale
        cx, cy = cx * s, cy * s
        d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=LOGO_DOT)
    return im.resize((size, size), Image.LANCZOS)


def write_ico(path, sizes):
    """Multi-size .ico with an individually drawn image per size (BMP entries for old APIs)."""
    imgs = [draw_logo(n) for n in sizes]
    imgs[-1].save(path, format="ICO", sizes=[(n, n) for n in sizes], append_images=imgs[:-1], bitmap_format="bmp")


def build_app_icons():
    """Icon embedded in verilume.exe (build.rs) and the installer, plus the window icon PNG."""
    assets = ROOT / "assets"
    assets.mkdir(exist_ok=True)
    write_ico(assets / "verilume.ico", ICON_SIZES)
    draw_logo(256).save(assets / "icon-256.png", optimize=True)


def build_icons():
    """Logo, favicons, app icons and the VS Code extension icon (no screenshots needed)."""
    img = DOCS / "img"
    img.mkdir(parents=True, exist_ok=True)
    (img / "logo.svg").write_text(
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">'
        f'<rect width="512" height="512" rx="112" fill="{LOGO_BG}"/>{logo_svg_shapes()}</svg>\n',
        encoding="utf-8",
    )
    draw_logo(180).save(img / "apple-touch-icon.png", optimize=True)
    draw_logo(192).save(img / "icon-192.png", optimize=True)
    draw_logo(512).save(img / "icon-512.png", optimize=True)
    write_ico(DOCS / "favicon.ico", [16, 32, 48])
    build_app_icons()
    vscode = ROOT / "packaging" / "vscode"
    if vscode.exists():
        draw_logo(128).save(vscode / "icon.png", optimize=True)


def build_images(shots):
    from PIL import Image
    img = DOCS / "img"
    img.mkdir(parents=True, exist_ok=True)
    for name in SHOTS:
        src = shots / f"{name}.png"
        if not src.exists():
            raise SystemExit(f"missing {src}; run: verilume --screenshots {shots} testdata/random-lines-10g.txt")
        im = Image.open(src).convert("RGB")
        # Lossless is both smaller and sharper than lossy WebP for flat UI screenshots.
        im.save(img / f"{name}.webp", "WEBP", lossless=True, method=6)
        # Software centres and the AppImage catalog take PNG screenshots (named in
        # packaging/linux/io.github.guangzhuwu.verilume.metainfo.xml).
        if name in APPSTREAM_SHOTS:
            (img / "appstream").mkdir(exist_ok=True)
            im.save(img / "appstream" / f"{name}.png", optimize=True)
    build_icons()
    build_og_image(shots, img / "og-image.png")


def build_og_image(shots, out):
    """Social preview (Open Graph / Twitter / GitHub): 1280x640. It needs only shots/hero.png, so it
    can be rebuilt alone when its text changes, without re-encoding the other images."""
    from PIL import Image, ImageDraw, ImageFilter
    W, H = 1280, 640
    og = Image.new("RGB", (W, H), "#0b0f17")
    d = ImageDraw.Draw(og)
    for y in range(H):  # subtle vertical gradient
        c = int(11 + 10 * y / H)
        d.line([(0, y), (W, y)], fill=(c, c + 4, c + 12))
    hero = Image.open(shots / "hero.png").convert("RGB")
    shot = hero.resize((760, 507), Image.LANCZOS)
    x0, y0 = 560, 96
    shadow = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    ImageDraw.Draw(shadow).rounded_rectangle([x0 - 4, y0 + 10, x0 + 760, y0 + 530], radius=18, fill=(0, 0, 0, 170))
    og.paste(shadow.filter(ImageFilter.GaussianBlur(18)), (0, 0), shadow.filter(ImageFilter.GaussianBlur(18)))
    mask = Image.new("L", shot.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, shot.size[0] - 1, shot.size[1] - 1], radius=14, fill=255)
    og.paste(shot, (x0, y0), mask)
    d = ImageDraw.Draw(og)
    d.rounded_rectangle([x0, y0, x0 + 759, y0 + 506], radius=14, outline="#334155", width=2)
    og.paste(draw_logo(96), (64, 72), draw_logo(96))
    d.text((176, 80), "Verilume", font=font(["segoeuib.ttf", "DejaVuSans-Bold.ttf"], 64), fill="#f8fafc")
    big = font(["segoeuib.ttf", "DejaVuSans-Bold.ttf"], 46)
    for i, line in enumerate(["Open 50 GB text", "files without waiting"]):
        d.text((64, 214 + i * 58), line, font=big, fill="#f8fafc")
    small = font(["segoeui.ttf", "DejaVuSans.ttf"], 26)
    for i, line in enumerate(["Search at 4 GB/s · edit · atomic save", "~100 MB of RAM for a 10 GB file"]):
        d.text((64, 350 + i * 38), line, font=small, fill="#94a3b8")
    chip = font(["segoeuib.ttf", "DejaVuSans-Bold.ttf"], 22)
    x = 64
    for label in ["Free · MIT", "Windows · Linux · macOS", "Rust"]:
        w = d.textlength(label, font=chip) + 32
        if x + w > x0 - 24:  # keep clear of the screenshot
            break
        d.rounded_rectangle([x, 470, x + w, 512], radius=21, fill="#132a2a", outline="#2dd4bf", width=2)
        d.text((x + 16, 476), label, font=chip, fill="#5eead4")
        x += w + 12
    d.text((64, 560), "guangzhuwu.github.io/Verilume", font=small, fill="#64748b")
    og.save(out, optimize=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--shots", default=str(ROOT / "target" / "shots"))
    ap.add_argument("--no-images", action="store_true")
    ap.add_argument("--icons-only", action="store_true", help="rebuild logo/icons without screenshots")
    a = ap.parse_args()
    if a.icons_only:
        build_icons()
    elif not a.no_images:
        build_images(Path(a.shots))
    else:
        build_icons()
    for lang in LANGS:
        d = DOCS if lang == "en" else DOCS / lang
        d.mkdir(parents=True, exist_ok=True)
        (d / "index.html").write_text(page(lang), encoding="utf-8", newline="\n")
        for g in GUIDES[lang]:
            gd = d / "guides" / g["slug"]
            gd.mkdir(parents=True, exist_ok=True)
            (gd / "index.html").write_text(guide_page(lang, g), encoding="utf-8", newline="\n")
    (DOCS / "404.html").write_text(not_found(), encoding="utf-8", newline="\n")
    (DOCS / "sitemap.xml").write_text(sitemap(), encoding="utf-8", newline="\n")
    (DOCS / "site.webmanifest").write_text(manifest(), encoding="utf-8", newline="\n")
    (DOCS / ".nojekyll").write_text("", encoding="utf-8")
    print("site written to", DOCS)


if __name__ == "__main__":
    main()
