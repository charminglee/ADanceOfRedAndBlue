# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


import argparse
import ast
import json
import re
import shutil
import subprocess
import wave
from pathlib import Path
from tempfile import TemporaryDirectory

from convert_chart import ROOT, TEMP, Chart, convert_chart
from adrb_scripts.common.config import SCREEN_RANGE
from adrb_scripts.lib.chart import CHART_SOUND_PREFIX


SOUND_DIRECTORY = Path("sounds/adrb")
DEFINITIONS_PATH = Path("sounds/sound_definitions.json")
RP = ROOT / "src" / "rp"
COUNT_AUDIO = ROOT / "assets" / "sounds" / "count.ogg"
SAMPLE_RATE = 48000
BITRATE = "96k"
FFMPEG_FLAGS = ("-nostdin", "-hide_banner", "-loglevel", "error", "-xerror", "-abort_on", "empty_output")


def read_chart(path, song):
    """
    读取原始 JSON 谱或项目的 CHART 字面量，并复用运行时的谱面编译。
    """
    content = path.read_text(encoding="utf-8-sig")
    if path.suffix.lower() == ".py":
        # 从声明的 CHART 字面量提取谱面数据。
        for statement in ast.parse(content, filename=str(path)).body:
            if isinstance(statement, ast.Assign) and any(
                isinstance(target, ast.Name) and target.id == "CHART" for target in statement.targets
            ):
                return Chart("adrb_scripts.lib.charts." + song, ast.literal_eval(statement.value))
        raise ValueError("Python 谱面缺少 CHART 字面量")

    # 原始谱面的音频文件名由本次构建参数提供。
    source = json.loads(content)
    source['settings']['songFilename'] = song + ".ogg"
    data, _ = convert_chart(source)
    return Chart("adrb_scripts.lib.charts." + song, data)


def audio_definitions(chart):
    """
    为开局和各检查点的完整音轨生成音效注册和资源包相对路径。
    """
    directory = SOUND_DIRECTORY / chart.id
    sounds = {step: sound for step, _, sound in chart.music}
    definitions = {}
    outputs = []
    for step in sorted(chart.checkpoints | {chart.first_step}):
        sound = "{0}{1}.{2}".format(CHART_SOUND_PREFIX, chart.id, step)
        if sounds[step] != sound:
            raise ValueError("{0}: expected sound {1}, got {2}".format(chart.path, sound, sounds[step]))
        path = directory / (str(step) + ".ogg")
        definitions[sound] = {
            'category': "record",
            'min_distance': 1,
            'max_distance': int(SCREEN_RANGE),
            'sounds': [{'name': path.with_suffix("").as_posix(), 'stream': False}],
        }
        outputs.append(path)
    return definitions, outputs


def decode_audio(ffmpeg, source, target, *options):
    """
    统一解码为 48 kHz PCM，让裁切和倒数共用同一个采样轴。
    """
    subprocess.run(
        [
            ffmpeg, *FFMPEG_FLAGS, "-i", str(source), "-map", "0:a:0",
            "-ar", str(SAMPLE_RATE), "-c:a", "pcm_s16le", *options, str(target),
        ],
        check=True,
    )


def write_countdown(path, cue_samples, params, clip):
    """
    按样本位置写入倒数，每次响铃截到下一次倒数开始。
    """
    frame_size = params.nchannels * params.sampwidth
    silence = bytes(SAMPLE_RATE * frame_size)
    cursor = 0
    ends = cue_samples[1:] + (cue_samples[-1] + params.nframes,)
    with wave.open(str(path), "wb") as track:
        track.setparams(params)
        for sample, end in zip(cue_samples, ends):
            # 分块填充各次倒数之间的空白。
            gap = (sample - cursor) * frame_size
            while gap > len(silence):
                track.writeframesraw(silence)
                gap -= len(silence)
            track.writeframesraw(silence[:gap])
            frames = min(params.nframes, end - sample)
            track.writeframesraw(clip[:frames * frame_size])
            cursor = sample + frames


def build_audio(ffmpeg, source, chart, destination):
    """
    生成首砖和每个恢复砖的完整 OGG，全部编码成功后再发布。
    """
    # 在同一采样轴上定位预播起点、正式入点和各声倒数。
    entries = {}
    music_times = {step: at for step, at, _ in chart.music}
    for step in sorted(chart.checkpoints | {chart.first_step}):
        cues = chart.count_in_cues(step)
        origin_sample = round(chart.song_origin(step) * SAMPLE_RATE)
        music_time = music_times[step]
        start_sample = round(chart.resume_music_start(step, music_time) * SAMPLE_RATE)
        entry_sample = round(music_time * SAMPLE_RATE)
        cue_samples = tuple(sorted({round(at * SAMPLE_RATE) - origin_sample for at in cues}))
        entries[step] = (start_sample, entry_sample, start_sample - origin_sample, cue_samples)

    # 避免用生成文件替换输入音频，并在编码前发现无法用作文件的输出路径。
    source_path = source.resolve()
    for step in entries:
        output = destination / (str(step) + ".ogg")
        if output.resolve() == source_path or output.is_dir():
            raise ValueError("输出路径无法用于构建（{0}）".format(output))

    TEMP.mkdir(exist_ok=True)
    with TemporaryDirectory(prefix="resume-audio-", dir=TEMP) as directory:
        stage = Path(directory)
        music_path = stage / "music.wav"
        decode_audio(ffmpeg, source, music_path)
        with wave.open(str(music_path), "rb") as music:
            channels = music.getnchannels()
            frames = music.getnframes()
        for step, (_, entry_sample, _, _) in entries.items():
            if entry_sample >= frames:
                raise ValueError("第 {0} 砖的原曲入点已超出完整音频长度".format(step))

        # 统一倒数音和原曲的声道数，同一批构建只解码一次倒数音。
        if any(cues for _, _, _, cues in entries.values()):
            count_path = stage / "count.wav"
            decode_audio(ffmpeg, COUNT_AUDIO, count_path, "-ac", str(channels))
            with wave.open(str(count_path), "rb") as count:
                count_params = count.getparams()
                count_clip = count.readframes(count_params.nframes)

        outputs = []
        for step, (start_sample, entry_sample, delay, cues) in entries.items():
            command = [ffmpeg, *FFMPEG_FLAGS, "-i", str(music_path)]
            # 负入点保留在时间轴上，原曲内容从第一个样本开始。
            filters = "[0:a:0]atrim=start_sample={0},asetpts=PTS-STARTPTS".format(max(0, start_sample))
            if start_sample < entry_sample:
                filters += ",afade=t=in:nb_samples={0}".format(entry_sample - start_sample)
            filters += ",adelay={0}S:all=1".format(delay)
            if cues:
                countdown_path = stage / "countdown.wav"
                write_countdown(countdown_path, cues, count_params, count_clip)
                command.extend(("-i", str(countdown_path)))
                filters += "[music];[music][1:a:0]amix=inputs=2:duration=longest:normalize=0"
            # 按混音后的样本数生成连续时间戳，避免短倒数轨结束时破坏编码顺序。
            filters += ",asetpts=N/SR/TB[audio]"
            target = stage / (str(step) + ".ogg")
            command.extend((
                "-filter_complex", filters, "-map", "[audio]", "-c:a", "libvorbis",
                "-b:a", BITRATE, "-minrate", BITRATE, "-maxrate", BITRATE, str(target),
            ))
            subprocess.run(command, check=True)
            outputs.append(target)

        destination.mkdir(parents=True, exist_ok=True)
        for target in outputs:
            target.replace(destination / target.name)
    return len(entries)


def main():
    """
    读取三个必填参数，将开局和检查点音轨写入资源包的曲目目录。
    """
    parser = argparse.ArgumentParser(description="按谱面入口生成 96 kbps OGG 完整音轨")
    parser.add_argument("audio", type=Path, help="完整音频文件路径")
    parser.add_argument("chart", type=Path, help="谱面文件路径（原始 JSON 谱或项目的 .py 谱）")
    parser.add_argument("song", help="谱面模块名，作为 src/rp/sounds/adrb 下的目录名")
    parser.add_argument("--ffmpeg", default="ffmpeg", help="FFmpeg 可执行文件，需支持 libvorbis")
    args = parser.parse_args()

    # 曲名只占一个目录层级，源文件必须由调用方明确提供。
    if not re.fullmatch(r"[a-z][a-z0-9_]*", args.song):
        parser.error("曲名须以小写字母开头，只含小写字母、数字和下划线")
    if not args.audio.is_file():
        parser.error("完整音频文件不存在（{0}）".format(args.audio))
    ffmpeg = shutil.which(args.ffmpeg)
    if not ffmpeg:
        parser.error("找不到 FFmpeg，可用 --ffmpeg 指定可执行文件")

    try:
        chart = read_chart(args.chart, args.song)
    except (OSError, KeyError, SyntaxError, TypeError, ValueError) as error:
        parser.error("谱面 {0} 读取或校验失败（{1}）".format(args.chart, error))

    destination = RP / SOUND_DIRECTORY / chart.id
    definitions = RP / DEFINITIONS_PATH
    try:
        # 音频全部成功后，再一起发布文件和注册；移除本曲目失效的恢复入口。
        TEMP.mkdir(exist_ok=True)
        with TemporaryDirectory(prefix="resume-build-", dir=TEMP) as directory:
            stage = Path(directory)
            generated, outputs = audio_definitions(chart)
            count = build_audio(ffmpeg, args.audio, chart, stage)
            data = json.loads(definitions.read_text(encoding="utf-8"))
            prefix = "{0}{1}.".format(CHART_SOUND_PREFIX, chart.id)
            removed = {
                name for name in data['sound_definitions']
                if name.startswith(prefix) and name not in generated
            }
            for name in removed:
                del data['sound_definitions'][name]
            data['sound_definitions'].update(generated)
            staged_definitions = stage / "sound_definitions.json"
            staged_definitions.write_text(json.dumps(data, indent=4, ensure_ascii=False) + "\n", encoding="utf-8")
            destination.mkdir(parents=True, exist_ok=True)
            for path in outputs:
                (stage / path.name).replace(destination / path.name)
            staged_definitions.replace(definitions)
            for name in removed:
                floor = name[len(prefix):]
                if floor.isdecimal():
                    (destination / (floor + ".ogg")).unlink(missing_ok=True)
    except subprocess.CalledProcessError as error:
        parser.error("FFmpeg 生成 {0} 失败（退出码 {1}）".format(Path(error.cmd[-1]).name, error.returncode))
    except (OSError, ValueError, wave.Error) as error:
        parser.error("曲目音轨构建失败（{0}）".format(error))
    print("已生成 {0} 个 96 kbps OGG，输出到 {1}。".format(count, destination))


if __name__ == "__main__":
    main()
