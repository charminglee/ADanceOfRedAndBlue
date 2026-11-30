# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
为屏幕着色器和粒子界面生成共用的字形图集与 UV 索引。
"""


from hashlib import sha256
from pathlib import Path
from runpy import run_path

from PIL import Image, ImageDraw, ImageFont

from adrb_scripts.common.worlds import WORLDS
from adrb_scripts.modules.particle.ui.texts import (
    CALIBRATION_RANKS, DYNAMIC_GLYPHS, JUDGMENTS, MAP_LABELS, TEXTS, TITLE,
)


FONT = Path(__file__).resolve().parents[1] / "assets" / "font" / "TerrarumSansBitmap.otf"
ATLAS_PATH = Path("rp/textures/entity/adrb/font_atlas.png")
UV_PATH = Path("bp/adrb_scripts/modules/particle/ui/font_layout.py")
SHADER_PATH = Path("rp/shaders/glsl/adrb_font_layout.h")
CELL_SIZE = 64
COLUMNS = 16
ATLAS_SIZE = (COLUMNS * CELL_SIZE, 32 * CELL_SIZE)
FONT_SIZE = CELL_SIZE
LEFT = 4
BASELINE = 52


def _load_cache(source, signature):
    """
    只有字体配置和图集内容均匹配时，才复用上次构建的字形像素和 UV。
    """
    atlas_path, uv_path = source / ATLAS_PATH, source / UV_PATH
    if atlas_path.is_file() and uv_path.is_file():
        saved = run_path(str(uv_path))
        if saved['FONT_SIGNATURE'] == signature and saved['ATLAS_SHA256'] == sha256(atlas_path.read_bytes()).hexdigest():
            with Image.open(atlas_path) as image:
                return image.copy(), saved['GLYPH_UVS']
    return Image.new("RGBA", ATLAS_SIZE, (255, 255, 255, 0)), {}


def _add_glyphs(atlas, glyphs, requested):
    """
    按字符追加新字形，保留之前分配的图格。
    """
    missing = sorted(requested - glyphs.keys())
    if not missing:
        return
    if len(glyphs) + len(missing) > COLUMNS * (ATLAS_SIZE[1] // CELL_SIZE):
        raise ValueError("字体图集无法容纳全部字形")

    font = ImageFont.truetype(str(FONT), FONT_SIZE, layout_engine=ImageFont.Layout.BASIC)
    notdef = bytes(font.getmask("\U0010ffff"))
    draw = ImageDraw.Draw(atlas)
    for char in missing:
        if bytes(font.getmask(char)) == notdef:
            raise ValueError("TerrarumSansBitmap 缺少字形 {0!r}".format(char))
        left, top, right, bottom = font.getbbox(char, anchor="ls")
        if not (0 <= left + LEFT <= right + LEFT <= CELL_SIZE and 0 <= top + BASELINE <= bottom + BASELINE <= CELL_SIZE):
            raise ValueError("字形 {0!r} 超出统一图格".format(char))
        slot = len(glyphs)
        x, y = slot % COLUMNS * CELL_SIZE, slot // COLUMNS * CELL_SIZE
        draw.text((x + LEFT, y + BASELINE), char, fill="white", font=font, anchor="ls")
        glyphs[char] = x / ATLAS_SIZE[0], y / ATLAS_SIZE[1], font.getlength(char)


def _glyph_slot(entry):
    """
    将字形 UV 换算为统一图格编号。
    """
    u, v, _ = entry
    return int(v * ATLAS_SIZE[1] / CELL_SIZE) * COLUMNS + int(u * COLUMNS)


def _shader_run(text, glyphs, indent):
    """
    由字形进位生成片元所在的字符索引和字符内横坐标。
    """
    length = sum(glyphs[char][2] for char in text)
    lines = [
        "{0}x += {1:.6f};".format(indent, length / 2),
        "{0}if (x < 0.0) return vec3(-1.0);".format(indent),
    ]
    cursor = 0.0
    for index, char in enumerate(text):
        advance = glyphs[char][2]
        slot = _glyph_slot(glyphs[char])
        lines.append(
            "{0}if (x < {1:.6f}) return vec3({2}.0, x - {3:.6f}, {4}.0);".format(
                indent, cursor + advance, slot, cursor, index,
            )
        )
        cursor += advance
    lines.append("{0}return vec3(-1.0);".format(indent))
    return lines


def _shader_layout(glyphs):
    """
    为标题、局内判定和地图标注生成同一套字形取样布局。
    """
    lines = [
        "// 由 tools/build_font.py 生成。",
        "const highp vec2 FONT_ATLAS_SIZE = vec2({0}.0, {1}.0);".format(*ATLAS_SIZE),
        "const highp float FONT_COLUMNS = {0}.0;".format(COLUMNS),
        "const highp float FONT_CELL_SIZE = {0}.0;".format(CELL_SIZE),
        "const highp vec2 FONT_ORIGIN = vec2({0}.0, {1}.0);".format(LEFT, BASELINE),
    ]
    lines.extend([
        "",
        "highp vec3 titleFontGlyph(highp float x) {",
        *_shader_run(TITLE, glyphs, "    "),
        "}",
        "",
        "highp vec3 judgmentFontGlyph(highp float x, float grade) {",
    ])
    for text in dict.fromkeys(JUDGMENTS):
        grades = (index for index, label in enumerate(JUDGMENTS, 1) if label == text)
        condition = " || ".join("grade == {0}.0".format(grade) for grade in grades)
        lines.append("    if ({0}) {{".format(condition))
        lines.extend(_shader_run(text, glyphs, "        "))
        lines.append("    }")
    lines.extend([
        "    return vec3(-1.0);",
        "}",
    ])
    for key in MAP_LABELS:
        text = TEXTS[key]
        slots = [_glyph_slot(glyphs[char]) for char in text]
        advances = [glyphs[char][2] for char in text]
        slots.extend([-1] * (4 - len(slots)))
        advances.extend([0.0] * (4 - len(advances)))
        name = key.upper()
        lines.extend([
            "const highp vec4 MAP_{0}_GLYPHS = vec4({1});".format(
                name, ", ".join("{0}.0".format(slot) for slot in slots),
            ),
            "const highp vec4 MAP_{0}_ADVANCES = vec4({1});".format(
                name, ", ".join("{0:.6f}".format(advance) for advance in advances),
            ),
            "const highp float MAP_{0}_WIDTH = {1:.6f};".format(
                name, sum(advances),
            ),
        ])
    return "\n".join(lines + [""])


def build_font(charts, source, stage):
    """
    保存字形图集，以及 Python 粒子和 GLSL 共用的 UV 与进位。
    """
    credits = {
        path: (chart.artist, "BPM {0:.6g}".format(60.0 / chart.base_beat))
        for path, chart in sorted(charts.items())
    }
    requested = set(TITLE + DYNAMIC_GLYPHS + CALIBRATION_RANKS + "".join(JUDGMENTS) + "".join(TEXTS.values()))
    for world in WORLDS:
        requested.update(world['name'])
        for name, path in world['charts']:
            requested.update(name)
            requested.update("".join(credits[path]))

    signature = (sha256(FONT.read_bytes()).hexdigest(), ATLAS_SIZE, FONT_SIZE, CELL_SIZE, LEFT, BASELINE)
    atlas, glyphs = _load_cache(source, signature)
    _add_glyphs(atlas, glyphs, requested)
    for path in (ATLAS_PATH, UV_PATH, SHADER_PATH):
        (stage / path).parent.mkdir(parents=True, exist_ok=True)
    target = stage / ATLAS_PATH
    atlas.save(target, optimize=True)

    lines = [
        "# -*- coding: utf-8 -*-",
        "# 由 tools/build_font.py 生成。UV 为图格左上角坐标，进位以生成时的像素计。",
        "",
        "FONT_SIGNATURE = {0!r}".format(signature),
        "ATLAS_SHA256 = {0!r}".format(sha256(target.read_bytes()).hexdigest()),
        "ATLAS_SIZE = {0!r}".format(ATLAS_SIZE),
        "FONT_SIZE = {0}".format(FONT_SIZE),
        "CELL_SIZE = {0}".format(CELL_SIZE),
        "LEFT = {0}".format(LEFT),
        "BASELINE = {0}".format(BASELINE),
        "GLYPH_UVS = {",
    ]
    for char, entry in sorted(glyphs.items()):
        lines.append("    u{0}: {1!r},".format(ascii(char), entry))
    lines.extend(("}", "SONG_CREDITS = {"))
    for path, (artist, bpm) in credits.items():
        lines.append("    {0!r}: (u{1}, u{2}),".format(path, ascii(artist), ascii(bpm)))
    lines.extend(("}", ""))
    (stage / UV_PATH).write_text("\n".join(lines), encoding="utf-8")
    (stage / SHADER_PATH).write_text(_shader_layout(glyphs), encoding="utf-8")
    return ATLAS_PATH, UV_PATH, SHADER_PATH
