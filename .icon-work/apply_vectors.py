import re
from pathlib import Path

ROOT = Path(r"D:\code-main")
SOURCE = ROOT / ".icon-work" / "source.svg"
SOURCE_TEXT = SOURCE.read_text(encoding="utf-8")
INNER = SOURCE_TEXT[SOURCE_TEXT.index(">") + 1 : SOURCE_TEXT.rindex("</svg>")].strip("\n")


def embed(prefix: str, transform: str, indent: str = "") -> str:
    inner = INNER.replace("_4_5", f"_{prefix}").replace("xlink:href=", "href=")
    lines = inner.splitlines()
    body = "\n".join(f"{indent}{line}" for line in lines)
    return (
        f'{indent}<g transform="{transform}" fill="none">\n'
        f"{body}\n"
        f"{indent}</g>"
    )


def read_utf8(rel: str):
    raw = (ROOT / rel).read_bytes()
    bom = raw.startswith(b"\xef\xbb\xbf")
    text = raw.decode("utf-8-sig")
    return text, bom


def write_utf8(rel: str, text: str, bom: bool = False):
    data = text.encode("utf-8")
    if bom:
        data = b"\xef\xbb\xbf" + data
    (ROOT / rel).write_bytes(data)


def update_svg(rel: str, fn):
    text, bom = read_utf8(rel)
    before = text
    text = fn(text)
    assert text != before, f"no change in {rel}"
    write_utf8(rel, text, bom)
    print("updated", rel)


# --- Docs dark/light logos: replace the icon group, preserve wordmark ---
for rel, prefix in [
    ("apps/docs/src/assets/dark-logo.svg", "docsDark"),
    ("apps/docs/src/assets/light-logo.svg", "docsLight"),
]:
    def fn(text, prefix=prefix):
        group = embed(prefix, "translate(10 0) scale(0.2021484375)", "        ")
        group = "\n".join("      " + line if i == 0 else line for i, line in enumerate(group.splitlines()))
        # embed() already indents with 8 spaces; adjust cleanly instead
        group = embed(prefix, "translate(10 0) scale(0.2021484375)", "        ")
        replacement = '<g id="icon">\n' + group + "\n      </g>"
        new_text, count = re.subn(
            r'<g id="icon" fill="#[0-9a-fA-F]+">.*?</g>',
            replacement,
            text,
            count=1,
            flags=re.S,
        )
        assert count == 1, f"icon group not found in {rel}"
        return new_text

    update_svg(rel, fn)

# --- Labrinth logo, IDE icon, sidebar home: full-canvas 512x514 vector ---
for rel, prefix in [
    ("apps/labrinth/assets/logo.svg", "labrinthLogo"),
    (".idea/icon.svg", "ideaIcon"),
    ("apps/frontend/src/assets/images/sidebar/home.svg", "sidebarHome"),
]:
    def fn(text, prefix=prefix):
        match = re.match(r"(?s)^(\s*<svg\b[^>]*>)(.*)(</svg>\s*)$", text)
        assert match, f"svg envelope not matched in {rel}"
        opener, _, closer = match.groups()
        group = embed(prefix, "translate(0 1) scale(0.5)", "  ")
        return f"{opener}\n{group}\n{closer}"

    update_svg(rel, fn)

# --- 404 illustration: replace emblem zero inside outer transform ---
for rel in [
    "apps/frontend/src/assets/images/404.svg",
    "packages/assets/branding/404.svg",
]:
    def fn(text):
        start_marker = '    <g transform="matrix(1,0,0,1,0,-0.0649902)">\n      <g transform="matrix(1.04827'
        start = text.index(start_marker)
        end_marker = "\n    </g>\n  </g>\n</svg>"
        end = text.index(end_marker, start)
        group = embed(
            "notFound",
            "matrix(1.205078125,0,0,1.205078125,1155.406,1192.33)",
            "    ",
        )
        group = group.replace(
            'fill="none">',
            'fill="none" style="fill-rule:nonzero;clip-rule:nonzero">',
            1,
        )
        new_text = text[:start] + group + text[end:]
        return new_text

    update_svg(rel, fn)

# --- Modrinth Plus badge: vector artwork + plus badge ---
def update_plus():
    rel = "packages/assets/branding/modrinth-plus.svg"
    text, bom = read_utf8(rel)
    group = embed("modrinthPlus", "translate(0 0) scale(0.5)", "\t")
    new_text = (
        '<svg width="512" height="512" viewBox="0 0 512 512" xmlns="http://www.w3.org/2000/svg">\n'
        f"{group}\n"
        '\t<circle cx="402" cy="402" r="96" fill="#7c3aed" stroke="#0b1220" stroke-width="12"/>\n'
        '\t<path d="M402 352v100M352 402h100" stroke="#ffffff" stroke-width="30" stroke-linecap="round"/>\n'
        "</svg>\n"
    )
    assert text != new_text
    write_utf8(rel, new_text, bom)
    print("updated", rel)


update_plus()

# --- ModrinthServersIcon in UI package and website ---
for rel, prefix in [
    ("packages/ui/src/components/servers/ModrinthServersIcon.vue", "serversIconUi"),
    ("apps/frontend/src/components/brand/ModrinthServersIcon.vue", "serversIconWeb"),
]:
    text, bom = read_utf8(rel)
    group = embed(prefix, "translate(0 0) scale(0.23828125)", "\t\t")
    new_text, count = re.subn(
        r'<image\s+href="data:image/png;base64,[^"]+"\s+x="0"\s+y="0"\s+width="244"\s+height="244"\s*/>',
        lambda _: group,
        text,
        count=1,
        flags=re.S,
    )
    assert count == 1, f"image tag not found in {rel}"
    write_utf8(rel, new_text, bom)
    print("updated", rel)

# --- packages/ui TextLogo: replace ring emblem with vector artwork ---
rel = "packages/ui/src/components/brand/TextLogo.vue"
text, bom = read_utf8(rel)
group = embed("textLogo", "translate(0 0) scale(0.576171875)", "\t\t")
new_text, count = re.subn(
    r'\t\t<g fill="var\(--color-brand\)">.*?\t\t</g>',
    lambda _: group,
    text,
    count=1,
    flags=re.S,
)
assert count == 1, "ring group not found in TextLogo.vue"
new_text = new_text.replace(
    '\t\tviewBox="0 0 3307 593"\n\t\t:class="{ animate }"\n\t>',
    '\t\tviewBox="0 0 3307 593"\n\t>',
)
cut = new_text.index("\n<script setup>")
new_text = new_text[:cut].rstrip() + "\n"
write_utf8(rel, new_text, bom)
print("updated", rel)

# --- packages/ui AnimatedLogo: vector artwork with pulse animation ---
rel = "packages/ui/src/components/brand/AnimatedLogo.vue"
text, bom = read_utf8(rel)
group = embed("animatedLogo", "translate(0 0) scale(0.576171875)", "\t\t\t")
new_text = f"""<template>
\t<div class="animated-kumo-logo">
\t\t<svg
\t\t\twidth="100%"
\t\t\theight="100%"
\t\t\tviewBox="0 0 590 591"
\t\t\txmlns="http://www.w3.org/2000/svg"
\t\t\trole="presentation"
\t\t>
{group}
\t\t</svg>
\t</div>
</template>

<style lang="scss" scoped>
.animated-kumo-logo {{
\theight: 5rem;
\tposition: relative;

\tsvg {{
\t\twidth: 5rem;
\t\theight: 5rem;
\t\tanimation: kumo-pulse 2.4s ease-in-out infinite;
\t\ttransform-origin: center;
\t}}

\t@keyframes kumo-pulse {{
\t\t0%,
\t\t100% {{
\t\t\ttransform: scale(0.94);
\t\t\topacity: 0.85;
\t\t}}
\t\t50% {{
\t\t\ttransform: scale(1);
\t\t\topacity: 1;
\t\t}}
\t}}
}}
</style>
"""
write_utf8(rel, new_text, bom)
print("updated", rel)
print("done")
