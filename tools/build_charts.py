# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-27
#  ⠀
# =================================================


import argparse
import json
import re
import subprocess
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
SOUND_PREFIX = "adrb.chart."
SOUND_DIRECTORY = Path("sounds/adrb")
DEFINITIONS_PATH = Path("sounds/sound_definitions.json")
CHART_MODULE = re.compile(r"adrb_scripts\.lib\.charts\.[a-z][a-z0-9_]*")
LABEL_WIDTH = 512
LABEL_HEIGHT = 32


# 复用游戏端的谱面解析，保持切片和实际开局使用同一时间轴。
sys.path.insert(0, str(ROOT / "src" / "bp"))
from adrb_scripts.lib.chart import load_chart
from adrb_scripts.common.worlds import SONG_LABEL_ROWS, SONG_LABELS, WORLD_IDS, WORLDS
from build_tracks import build_tracks
from build_resume_audio import audio_definitions, build_audio as build_resume_audio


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


def build_audio(chart, ffmpeg, stage):
    """
    沿谱面的播放时间轴切割原曲，并按起始砖号命名切片。
    """
    source = SOURCE_AUDIO / (chart.source_music or "{0}.ogg".format(chart.id))
    if not source.is_file():
        raise FileNotFoundError(source)
    segments = chart.music_cues(chart.first_step)
    # 同一时刻共用切片时，文件名使用最早引用该切片的砖号。
    floors = {}
    for step, _, sound in chart.music:
        floors.setdefault(sound, step)

    definitions = {}
    outputs = []
    for index, (at, sound) in enumerate(segments):
        floor = floors[sound]
        expected = "{0}{1}.{2}".format(SOUND_PREFIX, chart.id, floor)
        if sound != expected:
            raise ValueError("{0}: expected sound {1}, got {2}".format(chart.path, expected, sound))
        path = SOUND_DIRECTORY / chart.id / ("{0}.ogg".format(floor))
        target = stage / path
        target.parent.mkdir(parents=True, exist_ok=True)

        # 重新编码时 FFmpeg 在指定时刻精确切割，空乐段直接报告失败。
        command = [ffmpeg, "-nostdin", "-hide_banner", "-loglevel", "error", "-abort_on", "empty_output",
                   "-ss", "{0:.9f}".format(at), "-i", str(source)]
        if index + 1 < len(segments):
            command.extend(("-t", "{0:.9f}".format(segments[index + 1][0] - at)))
        command.extend(("-map", "0:a:0", "-c:a", "libvorbis", "-q:a", "5", str(target)))
        subprocess.run(command, check=True)

        definitions[sound] = {
            'category': "record",
            'min_distance': 1,
            'max_distance': 16,
            'sounds': [{'name': path.with_suffix("").as_posix(), 'stream': False}],
        }
        outputs.append(path)
    return definitions, outputs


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
    校验世界和谱面，生成整条轨道、选曲字图、曲目切片和音效注册。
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
            if not name.startswith((SOUND_PREFIX, "adrb.resume."))
        }
        generated = {}
        for path, chart in paths.items():
            if chart.source_music or any(sound.startswith(SOUND_PREFIX) for _, _, sound in chart.music):
                sounds, clips = build_audio(chart, args.ffmpeg, stage)
                generated.update(sounds)
                outputs.extend(clips)
            else:
                for _, _, sound in chart.music:
                    if sound not in base:
                        raise ValueError("{0}: unregistered sound {1}".format(path, sound))

            # 玩家续播和旁观者切片必须在同一批构建中使用相同的谱面时间轴。
            if chart.resume_audio:
                source = SOURCE_AUDIO / (chart.source_music or "{0}.ogg".format(chart.id))
                build_resume_audio(args.ffmpeg, source, chart, stage / SOUND_DIRECTORY / chart.id / "resume")
                sounds, clips = audio_definitions(chart)
                generated.update(sounds)
                outputs.extend(clips)

        data['sound_definitions'] = dict(base, **generated)
        if data['sound_definitions'] != registered:
            target = stage / DEFINITIONS_PATH
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(json.dumps(data, indent=4, ensure_ascii=False) + "\n", encoding="utf-8")
            outputs.append(DEFINITIONS_PATH)

        _publish(stage, outputs)

        # 只清理由本脚本注册、现已移除的乐段。
        for name in registered.keys() - data['sound_definitions'].keys():
            prefix = "adrb.resume." if name.startswith("adrb.resume.") else SOUND_PREFIX
            chart_id, floor = name[len(prefix):].split(".")
            if re.fullmatch(r"[a-z][a-z0-9_]*", chart_id) and floor.isdecimal():
                directory = RP / SOUND_DIRECTORY / chart_id
                if prefix == "adrb.resume.":
                    directory /= "resume"
                (directory / (floor + ".ogg")).unlink(missing_ok=True)
    print("已生成 {0} 首谱面的轨道、选曲与音频资源。".format(len(paths)))


if __name__ == "__main__":
    main()
