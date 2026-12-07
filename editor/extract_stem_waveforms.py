# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-08
#  ⠀
# =================================================


"""
使用开源库 Demucs (https://github.com/adefossez/demucs) 分离歌曲各乐器音轨，
并提取供制谱分析与 HTML 预览直接渲染的各乐器分离波形 JSON 数据。
"""


import argparse
import importlib.util
import json
import math
import os
import re
import subprocess
import sys
import wave
from pathlib import Path


_SCRIPT_PARENTS = Path(__file__).resolve().parents
PROJECT_ROOT = _SCRIPT_PARENTS[1] if len(_SCRIPT_PARENTS) > 1 else _SCRIPT_PARENTS[-1]
VENV_PYTHON_CANDIDATES = (
    PROJECT_ROOT / ".venv" / "Scripts" / "python.exe",
    PROJECT_ROOT / ".venv" / "bin" / "python",
)
DEFAULT_MODEL = "htdemucs_6s"
DEFAULT_FPS = 100
PROGRESS_PREFIX = "ADRB_PROGRESS"
PROGRESS_PATTERN = re.compile(r"(\d{1,3})%\|")


def emit_progress(percent, stage):
    """
    向标准输出写入一行结构化进度消息供编辑器实时解析。
    """
    clamped = max(0, min(100, int(percent)))
    print("{0} {1} {2}".format(PROGRESS_PREFIX, clamped, stage), flush=True)


# region Demucs 分轨 ==================================================


def resolve_default_python():
    """
    优先定位项目根目录 .venv 内的 Python 解释器，不存在时回退到当前解释器。
    """
    for candidate in VENV_PYTHON_CANDIDATES:
        if candidate.is_file():
            return str(candidate)
    return sys.executable


def ensure_demucs_available(python_executable):
    """
    检查目标 Python 环境中是否已安装 demucs，缺失时给出明确安装指引。
    """
    # 若使用当前解释器则直接用 importlib 检测，避免多余子进程开销。
    if Path(python_executable).resolve() == Path(sys.executable).resolve():
        if importlib.util.find_spec("demucs"):
            return
    else:
        check = subprocess.run(
            [
                python_executable,
                "-c",
                "import importlib.util, sys; sys.exit(0 if importlib.util.find_spec('demucs') else 1)",
            ],
            capture_output=True,
            text=True,
        )
        if check.returncode == 0:
            return

    raise RuntimeError(
        "未在解释器 {0} 中检测到 demucs 库。请先在项目虚拟环境中安装后再运行本脚本：\n"
        "  .venv\\Scripts\\python.exe -m pip install -U demucs\n"
        "或从官方仓库安装：\n"
        "  .venv\\Scripts\\python.exe -m pip install git+https://github.com/adefossez/demucs".format(
            python_executable
        )
    )


def run_demucs_separation(
    audio_path,
    output_dir,
    model=DEFAULT_MODEL,
    device="",
    python_executable="",
    force=False,
):
    """
    调用 demucs 分离音频乐器音轨，返回包含各分轨 WAV 文件的目录路径。
    """
    stem_dir = output_dir / model / audio_path.stem
    # 已有分轨且未强制重跑时直接复用缓存，减少重复推理耗时。
    if not force and stem_dir.is_dir() and list(stem_dir.glob("*.wav")):
        emit_progress(85, "正在提取波形")
        return stem_dir

    target_python = python_executable or resolve_default_python()
    ensure_demucs_available(target_python)
    output_dir.mkdir(parents=True, exist_ok=True)
    emit_progress(2, "正在加载分轨模型")

    # 组装 demucs 命令行参数，输出标准 16-bit PCM WAV 以便直接读取波形。
    command = [
        target_python,
        "-u",
        "-m",
        "demucs",
        "-n",
        model,
        "-o",
        str(output_dir),
    ]
    if device:
        command.extend(["-d", device])
    command.append(str(audio_path))

    # 合并标准输出与错误流，逐段解析 tqdm 百分比并实时转发给编辑器。
    child_env = dict(os.environ)
    child_env['PYTHONUNBUFFERED'] = "1"
    process = subprocess.Popen(
        command,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        env=child_env,
        bufsize=0,
    )
    tail_lines = []
    buffer = bytearray()
    downloading = False
    last_percent = 2

    def handle_segment(raw_segment):
        """
        解析单段输出文本，提取下载或推理百分比并保留末尾日志用于报错。
        """
        nonlocal downloading, last_percent
        text = raw_segment.decode("utf-8", errors="replace").strip()
        if not text:
            return
        if "Downloading:" in text:
            downloading = True
            emit_progress(last_percent, "正在下载分轨模型")
        elif "Separated tracks will be stored" in text or "seconds/s" in text:
            downloading = False

        match = PROGRESS_PATTERN.search(text)
        if match:
            raw_pct = min(100, int(match.group(1)))
            if downloading:
                mapped = 2 + int(raw_pct * 0.08)
                if mapped > last_percent:
                    last_percent = mapped
                emit_progress(last_percent, "正在下载分轨模型")
            else:
                mapped = 10 + int(raw_pct * 0.75)
                if mapped > last_percent:
                    last_percent = mapped
                emit_progress(last_percent, "正在分离音轨")
            return

        tail_lines.append(text)
        if len(tail_lines) > 20:
            del tail_lines[0]

    # 按字节流读取子进程输出，遇到回车或换行即刻处理，避免 tqdm 进度被行缓冲阻塞。
    if process.stdout:
        while True:
            chunk = process.stdout.read(256)
            if not chunk:
                break
            for byte in chunk:
                if byte in (10, 13):
                    handle_segment(bytes(buffer))
                    buffer.clear()
                else:
                    buffer.append(byte)
        if buffer:
            handle_segment(bytes(buffer))

    return_code = process.wait()
    if return_code != 0:
        detail = tail_lines[-1] if tail_lines else "退出码：{0}".format(return_code)
        raise RuntimeError("demucs 分离失败，{0}".format(detail))
    if not stem_dir.is_dir():
        raise FileNotFoundError(
            "未找到 demucs 输出目录：{0}".format(stem_dir)
        )
    emit_progress(85, "正在提取波形")
    return stem_dir


# endregion


# region 波形提取 ==================================================


def decode_pcm_chunk(raw_bytes, sample_width, channels):
    """
    将一段 PCM 字节流解码为混单声道后的归一化浮点振幅绝对值序列。
    """
    if not raw_bytes:
        return []

    # 优先使用 numpy 向量化解码以提升长曲处理速度。
    if importlib.util.find_spec("numpy"):
        import numpy as np

        if sample_width == 2:
            samples = np.frombuffer(raw_bytes, dtype="<i2").astype(np.float32) / 32768.0
        elif sample_width == 4:
            samples = np.frombuffer(raw_bytes, dtype="<i4").astype(np.float32) / 2147483648.0
        elif sample_width == 1:
            samples = (np.frombuffer(raw_bytes, dtype=np.uint8).astype(np.float32) - 128.0) / 128.0
        elif sample_width == 3:
            raw = np.frombuffer(raw_bytes, dtype=np.uint8).reshape(-1, 3)
            values = (
                raw[:, 0].astype(np.int32)
                | (raw[:, 1].astype(np.int32) << 8)
                | (raw[:, 2].astype(np.int32) << 16)
            )
            values = np.where(values >= 0x800000, values - 0x1000000, values)
            samples = values.astype(np.float32) / 8388608.0
        else:
            raise ValueError("不支持的 WAV 采样位宽：{0}".format(sample_width))

        if channels > 1:
            samples = samples.reshape(-1, channels).mean(axis=1)
        return np.abs(samples)

    # 无 numpy 时回退到纯标准库逐样本解码。
    frame_size = sample_width * channels
    total_frames = len(raw_bytes) // frame_size
    scale = float(1 << (8 * sample_width - 1)) if sample_width > 1 else 128.0
    mono = []
    for frame_index in range(total_frames):
        offset = frame_index * frame_size
        channel_sum = 0.0
        for channel_index in range(channels):
            start = offset + channel_index * sample_width
            part = raw_bytes[start:start + sample_width]
            if sample_width == 1:
                value = (part[0] - 128) / scale
            else:
                value = int.from_bytes(part, byteorder="little", signed=True) / scale
            channel_sum += value
        mono.append(abs(channel_sum / channels))
    return mono


def extract_wav_envelope(wav_path, fps=DEFAULT_FPS):
    """
    读取单个分轨 WAV 文件并按指定时间分辨率提取峰值包络与基础统计信息。
    """
    with wave.open(str(wav_path), "rb") as reader:
        sample_rate = reader.getframerate()
        channels = reader.getnchannels()
        sample_width = reader.getsampwidth()
        total_frames = reader.getnframes()
        duration = total_frames / float(sample_rate) if sample_rate else 0.0

        # 按每秒 fps 个窗口流式读取帧并计算每个窗口的峰值振幅。
        frames_per_bin = max(1, int(round(sample_rate / float(fps))))
        peaks = []
        square_sum = 0.0
        sample_count = 0

        while True:
            raw_bytes = reader.readframes(frames_per_bin)
            if not raw_bytes:
                break
            amplitudes = decode_pcm_chunk(raw_bytes, sample_width, channels)
            if len(amplitudes) == 0:
                continue
            if hasattr(amplitudes, "max"):
                bin_peak = float(amplitudes.max())
                square_sum += float((amplitudes * amplitudes).sum())
            else:
                bin_peak = max(amplitudes)
                square_sum += sum(value * value for value in amplitudes)
            sample_count += len(amplitudes)
            peaks.append(round(min(1.0, bin_peak), 4))

    rms = math.sqrt(square_sum / sample_count) if sample_count else 0.0
    max_peak = max(peaks) if peaks else 0.0
    return {
        'sample_rate': sample_rate,
        'duration': round(duration, 6),
        'max_peak': round(max_peak, 4),
        'rms': round(rms, 4),
        'peaks': peaks,
    }


def build_waveform_payload(audio_path, stem_dir, model, fps=DEFAULT_FPS):
    """
    汇总所有分离音轨的波形包络，组装可被制谱与 HTML 直接消费的数据结构。
    """
    # 按文件名顺序遍历分轨文件，不预设或输出乐器名称，交由模型依据音色识别。
    wav_paths = sorted(stem_dir.glob("*.wav"))

    stems = []
    duration = 0.0
    sample_rate = 0
    total_stems = len(wav_paths)
    for index, wav_path in enumerate(wav_paths, start=1):
        envelope = extract_wav_envelope(wav_path, fps=fps)
        duration = max(duration, envelope['duration'])
        sample_rate = envelope['sample_rate'] or sample_rate
        stems.append(
            {
                'id': "stem_{0}".format(index),
                'audio_path': wav_path.as_posix(),
                'max_peak': envelope['max_peak'],
                'rms': envelope['rms'],
                'peaks': envelope['peaks'],
            }
        )
        if total_stems:
            mapped = 85 + int((index / float(total_stems)) * 13)
            emit_progress(mapped, "正在提取波形 ({0}/{1})".format(index, total_stems))

    return {
        'source_audio': audio_path.as_posix(),
        'model': model,
        'sample_rate': sample_rate,
        'duration': round(duration, 6),
        'fps': fps,
        'stems': stems,
    }


# endregion


# region 命令行入口 ==================================================


def parse_args():
    """
    解析命令行参数。
    """
    parser = argparse.ArgumentParser(
        description="使用 Demucs 分离歌曲乐器音轨并导出多轨分离波形 JSON。"
    )
    parser.add_argument(
        "audio",
        help="输入音频文件路径（如 assets/songs/<song_id>.ogg）。",
    )
    parser.add_argument(
        "-o",
        "--output-dir",
        default="",
        help="输出目录，默认写入工作区 .tmp/<song_id>_stems。",
    )
    parser.add_argument(
        "--json-out",
        default="",
        help="波形 JSON 输出路径，默认为 <output-dir>/waveforms.json。",
    )
    parser.add_argument(
        "-m",
        "--model",
        default=DEFAULT_MODEL,
        help="Demucs 模型名称，默认 htdemucs_6s。",
    )
    parser.add_argument(
        "--fps",
        type=int,
        default=DEFAULT_FPS,
        help="每秒波形峰值采样点数，默认 100（10 ms 精度）。",
    )
    parser.add_argument(
        "-d",
        "--device",
        default="",
        help="推理设备（如 cuda / cpu），留空由 Demucs 自动选择。",
    )
    parser.add_argument(
        "--python",
        default=resolve_default_python(),
        help="运行 Demucs 所用的 Python 解释器路径，默认优先使用项目内 .venv 虚拟环境。",
    )
    parser.add_argument(
        "--force",
        action="store_true",
        help="忽略已有分轨缓存，强制重新运行 Demucs 分离。",
    )
    return parser.parse_args()


def main():
    """
    脚本主入口：执行 Demucs 分轨、提取各乐器波形并写出 JSON 文件。
    """
    args = parse_args()
    audio_path = Path(args.audio).resolve()
    if not audio_path.is_file():
        raise FileNotFoundError("未找到输入音频文件：{0}".format(audio_path))

    # 默认输出到工作区根目录的 .tmp/<song_id>_stems。
    if args.output_dir:
        output_dir = Path(args.output_dir).resolve()
    else:
        output_dir = (Path.cwd() / ".tmp" / "{0}_stems".format(audio_path.stem)).resolve()

    stem_dir = run_demucs_separation(
        audio_path=audio_path,
        output_dir=output_dir,
        model=args.model,
        device=args.device,
        python_executable=args.python,
        force=args.force,
    )
    payload = build_waveform_payload(
        audio_path=audio_path,
        stem_dir=stem_dir,
        model=args.model,
        fps=args.fps,
    )

    json_path = Path(args.json_out).resolve() if args.json_out else (output_dir / "waveforms.json")
    json_path.parent.mkdir(parents=True, exist_ok=True)
    json_path.write_text(
        json.dumps(payload, ensure_ascii=False, separators=(",", ":")),
        encoding="utf-8",
    )
    emit_progress(99, "正在载入音轨")
    print("分轨目录：{0}".format(stem_dir))
    print("波形文件：{0}".format(json_path))
    print(
        "已提取 {0} 条分轨波形（时长 {1:.2f}s，{2} 点/秒）：{3}".format(
            len(payload['stems']),
            payload['duration'],
            payload['fps'],
            ", ".join(stem['id'] for stem in payload['stems']),
        )
    )


if __name__ == "__main__":
    main()


# endregion
