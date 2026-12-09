# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-08
#  ⠀
# =================================================


"""
将模组的谱面、轨道图集和街机帧参数通过管道交给桌面编辑器。
"""


import ast
import json
import math
import re
import sys
import traceback
from collections import defaultdict
from pathlib import Path
from types import SimpleNamespace


ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / "editor"), str(ROOT / "tools"), str(ROOT / "src" / "bp")]

from preview_runtime import install_engine_adapters

install_engine_adapters()

from convert_chart import convert_chart, format_chart
from preview_atlas import compile_track_atlas
from adrb_scripts.common.constant import BeatGrade, ScreenMode
from adrb_scripts.lib.chart import Chart, EVENT_TYPES
from adrb_scripts.modules.arcade.rhythm import RhythmRun
from adrb_scripts.modules.renderer.background.background import song_position
from adrb_scripts.modules.renderer.board.board import BoardChart
from adrb_scripts.modules.renderer.board.track import TRACK_CHART_BASE, TRACK_NUMBERS
from adrb_scripts.modules.renderer.camera.cues import CameraTrack
from adrb_scripts.modules.renderer.client import RendererClient
from adrb_scripts.modules.renderer.packing import pack_camera_word
from adrb_scripts.modules.renderer.screen_effects import camera_motion, post_process_parameters
from adrb_scripts.modules.renderer.view import ScreenView


CHART_MODULES = {path.rsplit(".", 1)[-1].casefold(): path for path in TRACK_NUMBERS}
SCRUB_RESET_GAP = 0.25


def _background_chart_numbers():
    dispatch = ROOT / "src" / "rp" / "shaders" / "glsl" / "adrb_backgrounds.h"
    if not dispatch.is_file():
        return set()
    return {
        int(match.group(1))
        for match in re.finditer(r"\bchart\s*==\s*(\d+)\.0\b", dispatch.read_text(encoding="utf-8"))
    }


def _eval_vec2(expression):
    """
    解析着色器常量中的二维浮点向量表达式。
    """
    values = []
    for part in expression.split(","):
        tokens = part.strip().split("/")
        value = float(tokens[0].strip())
        for divisor in tokens[1:]:
            value /= float(divisor.strip())
        values.append(value)
    return (values[0], values[1])


def _load_screen_layout():
    """
    从构建时复制的模组着色器源码读取屏幕原点和网格缩放。
    """
    source = (ROOT / "src" / "rp" / "shaders" / "glsl" / "adrb_screen.fragment").read_text(encoding="utf-8")
    board_origin = _eval_vec2(re.search(r"BOARD_ORIGIN\s*=\s*vec2\(([^)]+)\)", source).group(1))
    grid_scale = _eval_vec2(re.search(r"BOARD_GRID_SCALE\s*=\s*vec2\(([^)]+)\)", source).group(1))
    authored_origin = _eval_vec2(re.search(r"authored\s*\?\s*vec2\(([^)]+)\)", source).group(1))
    return board_origin, authored_origin, grid_scale


BOARD_ORIGIN, AUTHORED_ORIGIN, BOARD_GRID_SCALE = _load_screen_layout()


class PreviewScreen(ScreenView):
    """
    在共用街机视图上记录模组镜头输出并提供编辑模式的自由镜头。
    """
    edit_camera = None
    view_camera = None
    _last_mod_camera = None

    def _start_scene(self, chart, camera_track, state):
        """
        包装模组镜头采样入口以记录每帧输出的原始镜头参数。
        """
        super()._start_scene(chart, camera_track, state)
        self._last_mod_camera = None
        if not self.camera:
            return
        original_frame = self.camera.frame
        authored = bool(camera_track)

        def tracked_frame(*args, **kwargs):
            """
            透传调用模组镜头并缓存本帧焦点、转角与缩放。
            """
            result = original_frame(*args, **kwargs)
            if authored:
                focus, rotation, zoom = result
            else:
                focus, rotation, zoom = result, 0.0, 1.0
            self._last_mod_camera = (focus, rotation, zoom, authored)
            return result

        self.camera.frame = tracked_frame

    def frame(self, now, input_offset, calibration_heading, landing=()):
        """
        在原版提交判定与背景数据前记录本帧镜头参数，并在编辑模式下写入自由镜头。
        """
        frame = super().frame(now, input_offset, calibration_heading, landing)
        session, feedback, track, orbit = frame
        size = self.board.chart.layout.tile_size
        if self.edit_camera:
            focus, rotation, zoom = self.edit_camera
            offset = tuple(round(value * size - anchor, 4) for value, anchor in zip(focus, track[:2]))
            camera = pack_camera_word(rotation, zoom, True)
            self.view_camera = {
                'focus': (float(focus[0]), float(focus[1])),
                'rotation': float(rotation) % 360.0,
                'zoom': float(zoom),
                'origin': AUTHORED_ORIGIN,
                'grid_scale': BOARD_GRID_SCALE,
            }
            return (session[:2] + (camera, session[3]), feedback, track, orbit[:2] + offset)

        focus, rotation, zoom, authored = self._last_mod_camera or ((0.0, 0.0), 0.0, 1.0, False)
        self.view_camera = {
            'focus': (float(focus[0]), float(focus[1])),
            'rotation': float(rotation) % 360.0,
            'zoom': float(zoom),
            'origin': AUTHORED_ORIGIN if authored else BOARD_ORIGIN,
            'grid_scale': BOARD_GRID_SCALE,
        }
        return frame


def _eval_chart_literal(node):
    """
    安全求值 Python 谱面字面量，支持常见容器与简单数字四则表达式。
    """
    if isinstance(node, ast.Constant):
        return node.value
    if isinstance(node, ast.Tuple):
        return tuple(_eval_chart_literal(item) for item in node.elts)
    if isinstance(node, ast.List):
        return [_eval_chart_literal(item) for item in node.elts]
    if isinstance(node, ast.Dict):
        if any(key is None for key in node.keys):
            raise ValueError("不支持字典解包字面量")
        return {
            _eval_chart_literal(key): _eval_chart_literal(value)
            for key, value in zip(node.keys, node.values)
        }
    if isinstance(node, ast.UnaryOp) and isinstance(node.op, (ast.UAdd, ast.USub)):
        value = _eval_chart_literal(node.operand)
        if type(value) not in (int, float):
            raise ValueError("一元运算符仅支持数字")
        return value if isinstance(node.op, ast.UAdd) else -value
    if isinstance(node, ast.BinOp) and isinstance(
        node.op, (ast.Add, ast.Sub, ast.Mult, ast.Div)
    ):
        left = _eval_chart_literal(node.left)
        right = _eval_chart_literal(node.right)
        if type(left) not in (int, float) or type(right) not in (int, float):
            raise ValueError("二元运算符仅支持数字")
        if isinstance(node.op, ast.Add):
            return left + right
        if isinstance(node.op, ast.Sub):
            return left - right
        if isinstance(node.op, ast.Mult):
            return left * right
        return left / right
    raise ValueError("不支持的谱面字面量节点: {0!r}".format(node))


def _read_py_chart(path):
    """
    解析 Python 谱面文件中的 CHART 字面量。
    """
    chart_path = Path(path)
    content = chart_path.read_text(encoding="utf-8-sig")
    tree = ast.parse(content, filename=str(chart_path))
    for statement in tree.body:
        if isinstance(statement, ast.Assign) and any(
            isinstance(target, ast.Name) and target.id == "CHART" for target in statement.targets
        ):
            data = _eval_chart_literal(statement.value)
            if not isinstance(data, dict) or 'angle_data' not in data or 'settings' not in data:
                raise ValueError("Python 谱面的 CHART 缺少 angle_data 或 settings")
            return data
    raise ValueError("Python 谱面缺少 CHART 字面量")


def _format_py_chart(source):
    """
    将内存中的谱面数据格式化为模组可导入的 Python 谱面源码。
    """
    if 'angle_data' in source:
        settings = dict(source['settings']) if 'settings' in source and source['settings'] else {}
        if 'note_count' in settings:
            settings['note_count'] = sum(1 for angle in source['angle_data'] if angle != 999)
        data = {
            'angle_data': source['angle_data'],
            'settings': settings,
            'actions': source['actions'] if 'actions' in source and source['actions'] else (),
        }
    else:
        data, _ = convert_chart(source)
    return format_chart(data)


class Preview(object):
    """
    将桌面播放时钟和输入映射到模组的街机状态。
    """
    def __init__(self, source, stem):
        name = stem.casefold()
        if 'angle_data' in source:
            # 模组 Python 谱面已包含编译后的字段，跳过格式转换并统一接管预览音频占位。
            settings = dict(source['settings']) if 'settings' in source and source['settings'] else {}
            settings.pop('note_count', None)
            settings.pop('audio_segments', None)
            settings.pop('audio_segment_timing', None)
            settings['song_filename'] = "preview.ogg"
            data = {
                'angle_data': source['angle_data'],
                'settings': settings,
                'actions': source['actions'] if 'actions' in source and source['actions'] else (),
            }
        else:
            if (source.get('_source') or {}).get('textAssetPath') == "internallevels/3/main":
                name = "test_chart3"
            # 3-X 沿用模组资源构建时为 step 标签指定的定时导入规则。
            timed_move_track_tag = "step" if name == "test_chart3" else None
            # 音轨实际由编辑器读取，模组只需用原曲的时间轴构造入口。
            settings = {'bpm': 120, 'songFilename': ""}
            settings.update(source.get('settings') or {})
            data, _ = convert_chart(
                dict(source, settings=settings, actions=source.get('actions') or ()),
                timed_move_track_tag=timed_move_track_tag,
            )
            data['settings']['song_filename'] = "preview.ogg"

        path = CHART_MODULES.get(name, "adrb_scripts.lib.charts.preview")
        background_numbers = _background_chart_numbers()
        number = TRACK_NUMBERS.get(path) or next(
            index for index in range(1, TRACK_CHART_BASE) if index not in background_numbers
        )
        self.chart = Chart(path, data)
        self.board = BoardChart(self.chart)
        if path not in TRACK_NUMBERS:
            self.board.track = tuple((x, y, float(number), word) for x, y, _, word in self.board.track)
        self.camera_track = CameraTrack(self.chart, self.board.tiles) if self.chart.has_camera else None
        if self.camera_track:
            # 桌面预览只有街机平面，将默认指向玩家视角的通道直接交给模组 CameraMotion 的街机通道执行。
            for channel in ('rotation_target', 'shake_target', 'pulse_target'):
                if getattr(self.camera_track, channel) == "Player":
                    setattr(self.camera_track, channel, "Arcade")
        self.chart_number = number
        self.run_id = None
        self.last_time = float("-inf")
        self.run = self.view = None
        self.previous_camera = ()

        # 编辑器检查器读取同一次编译的地砖位置和时刻。
        kinds = defaultdict(set)
        for action in data['actions']:
            if action['event_type'] in EVENT_TYPES:
                kinds[action['floor']].add(action['event_type'])
        self.steps = []
        for floor, arc in enumerate(self.chart.arcs):
            x, y = self.board.tiles[floor]
            labels = ["中旋 999"] if arc.auto else []
            labels.extend(kind for kind in EVENT_TYPES if kind in kinds[floor])
            self.steps.append({
                'center': (x, -y), 'direction': self.chart.directions[floor],
                'heading': arc.heading, 'midspin': arc.auto, 'time': arc.start,
                'end': arc.target, 'kind': " / ".join(labels) or "普通砖",
            })

    def _reset(self, at, run_id, playtest):
        """
        从谱面开头重建跳转位置之前的落砖和事件。
        """
        first = self.chart.first_step
        self.run = RhythmRun(self.chart, first, auto_play=True, no_fail=True)
        origin = self.run.origin
        state = {
            'anchor': (0, 0, 0), 'dimension': 0, 'menu': (0, 0, 0, 0), 'mode': ScreenMode.PLAY,
            'first_step': first, 'step': first, 'elapsed': 0.0, 'interrupted': False,
            'wrong_input': (), 'grade': BeatGrade.NONE, 'run': run_id,
        }
        screen = {'center': (0, 0, 0), 'yaw': 0, 'menu_at': origin, 'start': origin, 'origin': origin}
        self.view = PreviewScreen(state, screen, self.board, origin, self.camera_track)
        self.renderer = SimpleNamespace(screens={0: self.view})
        self.run_id = run_id
        self.previous_camera = ()
        self._autoplay(at, inclusive=not playtest)
        self.run.auto_play = not playtest

    def _autoplay(self, at, inclusive=True):
        """
        把每个自动落砖交给模组在它自己的拍点上判定。
        """
        while not self.run.finished:
            target = self.run.target_elapsed + self.run.origin
            if target > at or (target == at and not inclusive):
                break
            if not self._judge(target, True):
                break

    def _judge(self, at, pressed):
        """
        推进一次模组判定，并更新棋盘和镜头需要的状态。
        """
        previous = self.run.step
        elapsed = at - self.run.origin
        grade = self.run.update(elapsed, pressed)
        if grade == BeatGrade.NONE:
            return False
        state = self.view.state
        state.update(step=self.run.step, grade=self.run.feedback_grade, wrong_input=self.run.wrong_input)
        if self.run.finished:
            state['mode'] = ScreenMode.CLEAR
            state['elapsed'] = elapsed
        event = SimpleNamespace(id=0, run=self.run_id, result=(previous, self.run.step, grade, elapsed), now=at)
        RendererClient.AdrbJudgment(self.renderer, event)
        return True

    def _post_process(self, at, size):
        """
        按当前预览时钟和镜头生成着色器所需的向量。
        """
        effects = self.board.layout.screen_effects
        if not effects or not (effects.filters or effects.bloom):
            return {}
        view = self.view
        position = song_position(view.state, at, view.start, view.origin)
        if view.background:
            position = min(position, view.background[1])
        filters, bloom = effects.post_process_at(position)
        if not filters and not bloom:
            self.previous_camera = ()
            return {}

        motion = (0.0, 0.0)
        if effects.motion_blur:
            camera = tuple(view.view_camera[key] for key in ('focus', 'rotation', 'zoom'))
            sample = self.run_id, position, camera
            motion = camera_motion(self.previous_camera, sample)
            self.previous_camera = sample
        pixel = tuple(1.0 / max(1, axis) for axis in size)
        return {
            name: [value + (0.0,) * (4 - len(value)) for _, value in parameters]
            for name, parameters in post_process_parameters(filters, bloom, position, motion, pixel)
            if parameters
        }

    def frame(self, at, run_id, playtest, camera, inputs, size=(1, 1)):
        """
        返回本帧的棋盘、镜头和后处理参数。
        """
        if (
            run_id != self.run_id
            or at < self.last_time
            or (not playtest and self.last_time > float("-inf") and at - self.last_time > SCRUB_RESET_GAP)
        ):
            self._reset(min(at, inputs[0][0]) if inputs else at, run_id, playtest)
        if playtest:
            for pressed_at, target, edge in inputs:
                ignore = False
                if self.camera_track:
                    targets = () if target == "Any" else (target,)
                    event = SimpleNamespace(
                        id=0, run=self.run_id, edge=edge, targets=targets, elapsed=pressed_at - self.run.origin,
                    )
                    RendererClient.AdrbCameraInput(self.renderer, event)
                    ignore = event.ignore
                if edge == "Down" and not ignore:
                    self._judge(pressed_at, True)
            while not self.run.finished and self.run.is_overdue(at - self.run.origin):
                self._judge(at, False)
        else:
            self._autoplay(at)
        self.last_time = at
        self.view.edit_camera = camera
        self.view.draw(at, 0.0, None)
        position = max(0.0, song_position(self.view.state, at, self.view.start, self.view.origin))
        step = self.run.step
        clamped_step = min(step, len(self.chart.arcs) - 1)
        arc = self.chart.arcs[clamped_step]
        bpm = (60.0 / arc.beat) if arc.beat > 0.0 else 0.0
        tile_x, tile_y = self.board.tiles[clamped_step]
        orbit_deg, _ = arc.phase(position)
        orbit_rad = math.radians(orbit_deg)
        return {
            'uniforms': self.view.uniforms,
            'camera': self.view.view_camera,
            'effects': self._post_process(at, size),
            'song_time': position,
            'state': {
                'step': step,
                'finished': bool(self.run.finished),
                'bpm': float(bpm),
                'anchor': (float(tile_x), float(-tile_y)),
                'orbit': (float(math.cos(orbit_rad)), float(math.sin(orbit_rad))),
            },
        }


def main():
    """
    使用逐行 JSON 控制消息传输元数据，图集紧跟响应发送原始 RGB。
    """
    active = None
    output = sys.stdout.buffer
    for line in sys.stdin.buffer:
        pixels = b""
        candidate = None
        try:
            request = json.loads(line)
            if request['action'] == "compile":
                candidate = Preview(request['source'], request['stem'])
                size, pixels, limits, effects = compile_track_atlas(
                    candidate.chart, candidate.board.layout, candidate.chart_number,
                )
                data = {'steps': candidate.steps, 'size': size, 'limits': limits, 'effects': effects, 'menu': 0}
            elif request['action'] == "read_py":
                data = _read_py_chart(request['path'])
            elif request['action'] == "format_py":
                data = _format_py_chart(request['source'])
            elif request['action'] == "frame" and active:
                data = active.frame(
                    request['time'], request['run'], request['playtest'], request['camera'], request['inputs'],
                    request.get('size', (1, 1)),
                )
            else:
                raise ValueError("预览尚未载入谱面")
            response = json.dumps({'data': data}, allow_nan=False, ensure_ascii=False).encode("utf-8")
            if candidate:
                active = candidate
        except (
            AttributeError, IndexError, KeyError, OSError, OverflowError, StopIteration, SyntaxError, TypeError,
            ValueError,
        ) as error:
            traceback.print_exc(file=sys.stderr)
            pixels = b""
            response = json.dumps({'error': str(error)}, ensure_ascii=False).encode("utf-8")
        output.write(response + b"\n")
        output.write(pixels)
        output.flush()


if __name__ == "__main__":
    main()
