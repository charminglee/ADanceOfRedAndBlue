# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


import argparse
import json
import re
import sys
from importlib import import_module
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image, ImageDraw, ImageFont


ROOT = Path(__file__).resolve().parents[1]
RP = ROOT / "src" / "rp"
SOURCE_AUDIO = ROOT / "assets" / "songs"
FONT = ROOT / "assets" / "font" / "TerrarumSansBitmap.otf"
TEMP = ROOT / ".tmp"
CHART_MODULE = re.compile(r"adrb_scripts\.lib\.charts\.[a-z][a-z0-9_]*")
LABEL_WIDTH = 512
LABEL_HEIGHT = 32


# 复用游戏端的谱面解析，保持音轨和实际游玩使用同一时间轴。
sys.path.insert(0, str(ROOT / "src" / "bp"))
from adrb_scripts.lib.chart import CHART_SOUND_PREFIX, load_chart
from adrb_scripts.common.worlds import SONG_LABEL_ROWS, SONG_LABELS, WORLD_IDS, WORLDS
from build_tracks import build_tracks
from build_resume_audio import DEFINITIONS_PATH, SOUND_DIRECTORY, audio_definitions, build_audio


def build_labels():
    """
    将选曲界面和各世界的曲名渲染为等高字图行。
    """
    atlas = Image.new("RGBA", (LABEL_WIDTH, SONG_LABEL_ROWS * LABEL_HEIGHT), (255, 255, 255, 0))
    draw = ImageDraw.Draw(atlas)
    font = ImageFont.truetype(str(FONT), 24)
    for index, label in enumerate(SONG_LABELS):
        size = 24
        current = font
        left, top, right, bottom = current.getbbox(label)
        while right - left > LABEL_WIDTH - 16 and size > 8:
            size -= 1
            current = font.font_variant(size=size)
            left, top, right, bottom = current.getbbox(label)
        if right - left > LABEL_WIDTH - 16:
            raise ValueError("曲名过长，字图无法完整显示：{0}".format(label))
        x = (LABEL_WIDTH - (right - left)) // 2 - left
        y = index * LABEL_HEIGHT + (LABEL_HEIGHT - (bottom - top)) // 2 - top
        draw.text((x, y), label, font=current, fill=(255, 255, 255, 255))
    return atlas


def _publish(stage, outputs):
    """
    将完成的构建产物替换到资源包。
    """
    for path in outputs:
        target = RP / path
        target.parent.mkdir(parents=True, exist_ok=True)
        (stage / path).replace(target)


def main():
    """
    校验世界和谱面，生成整条轨道、选曲字图和开局、检查点音轨。
    """
    parser = argparse.ArgumentParser(description="生成红与蓝之舞的谱面配套资源")
    parser.add_argument("--ffmpeg", default="ffmpeg", help="FFmpeg 可执行文件")
    parser.add_argument("--tracks-only", action="store_true", help="只重建轨道贴图及着色器布局")
    args = parser.parse_args()
    if len(set(WORLD_IDS)) != len(WORLD_IDS):
        raise ValueError("worlds.py contains duplicated world ids")
    paths = {}
    for world in WORLDS:
        for name, path in world['charts']:
            if not name or not CHART_MODULE.fullmatch(path):
                raise ValueError("world {0}: invalid chart entry {1}".format(world['id'], path))
            if path not in paths:
                paths[path] = load_chart(path, import_module)

    # 先在工作区的临时目录生成全部产物，再发布到资源包。
    TEMP.mkdir(exist_ok=True)
    with TemporaryDirectory(prefix="chart-build-", dir=TEMP) as temp:
        stage = Path(temp)
        outputs = list(build_tracks(paths, build_labels(), stage))
        if args.tracks_only:
            _publish(stage, outputs)
            print("已生成 {0} 首谱面的完整轨道贴图。".format(len(paths)))
            return

        definitions_file = RP / DEFINITIONS_PATH
        data = json.loads(definitions_file.read_text(encoding="utf-8"))
        registered = data['sound_definitions']
        base = {
            name: entry for name, entry in registered.items()
            if not name.startswith(CHART_SOUND_PREFIX)
        }
        generated = {}
        for path, chart in paths.items():
            starts = chart.checkpoints | {chart.first_step}
            sounds = [sound for step, _, sound in chart.music if step in starts]
            if chart.source_music or any(sound.startswith(CHART_SOUND_PREFIX) for sound in sounds):
                definitions, clips = audio_definitions(chart)
                source = SOURCE_AUDIO / (chart.source_music or "{0}.ogg".format(chart.id))
                if not source.is_file():
                    raise FileNotFoundError(source)
                build_audio(args.ffmpeg, source, chart, stage / SOUND_DIRECTORY / chart.id)
                generated.update(definitions)
                outputs.extend(clips)
            else:
                for sound in sounds:
                    if sound not in base:
                        raise ValueError("{0}: unregistered sound {1}".format(path, sound))

        data['sound_definitions'] = dict(base, **generated)
        if data['sound_definitions'] != registered:
            target = stage / DEFINITIONS_PATH
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(json.dumps(data, indent=4, ensure_ascii=False) + "\n", encoding="utf-8")
            outputs.append(DEFINITIONS_PATH)

        _publish(stage, outputs)

        # 只清理由构建工具注册、现已移除的音轨。
        for name in registered.keys() - data['sound_definitions'].keys():
            entry = re.fullmatch(r"([a-z][a-z0-9_]*)\.([0-9]+)", name[len(CHART_SOUND_PREFIX):])
            if entry:
                chart_id, floor = entry.groups()
                (RP / SOUND_DIRECTORY / chart_id / (floor + ".ogg")).unlink(missing_ok=True)
    print("已生成 {0} 首谱面的轨道、选曲与音频资源。".format(len(paths)))


if __name__ == "__main__":
    main()
