# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-08
#  ⠀
# =================================================


"""
把本地街机对局的定时滤镜和辉光提交给玩家相机的全屏后处理。
"""


from math import cos, radians, sin

from ...common.constant import ScreenMode
from ...nuoyanlib.client import LvComp
from ..renderer.background.background import song_position
from ..renderer.background.config import SONG_BACKGROUNDS
from ..renderer.screen_effects import ATMOSPHERE_FILTERS, COLOR_FILTERS, DISTORTION_FILTERS, ScreenEffects


DISTORTION = "adrb_chart_distortion"
COLOR = "adrb_chart_color"
ATMOSPHERE = "adrb_chart_atmosphere"
BLOOM = "adrb_chart_bloom"
BOARD_MODES = (ScreenMode.READY, ScreenMode.PLAY, ScreenMode.FAIL, ScreenMode.CLEAR)


def _pass(material, scale=1.0):
    """
    定义使用屏幕颜色的后处理通道及其相对分辨率。
    """
    return {'material': material, 'render_target': {'width': scale, 'height': scale}, 'depth_enable': False}


def _definition(name, parameters, passes):
    """
    定义相互独立的后处理，按参数声明顺序对应 GLSL 的 EXTRA_VECTOR。
    """
    return {
        'name': name,
        'enable': False,
        'paras': [
            {'name': key, 'value': [0.0] * width, 'range': [-100000.0, 100000.0]}
            for key, width in parameters
        ],
        'pass_array': passes,
    }


DEFINITIONS = (
    _definition(DISTORTION, (('low', 4), ('high', 4), ('view', 4)), [_pass(DISTORTION)]),
    _definition(COLOR, (('low', 4), ('high', 4), ('pixel', 2)), [_pass(COLOR)]),
    _definition(ATMOSPHERE, (('low', 4), ('high', 4), ('time', 2)), [_pass(ATMOSPHERE)]),
    _definition(BLOOM, (('settings', 4), ('tint', 3)), [
        _pass("adrb_bloom_pick", 0.5), _pass("adrb_bloom_horizontal", 0.5),
        _pass("adrb_bloom_vertical", 0.5), _pass("adrb_bloom_combine"),
    ]),
)


def _filter_parameters(filters, names):
    """
    分开编码强度和开关，保留强度为零或负数的已启用滤镜。
    """
    active = sum(1 << index for index, name in enumerate(names) if name in filters)
    return tuple(filters.get(name, 0.0) for name in names), float(active)


class ArcadePostProcess(object):
    """
    根据本机玩家的原曲时钟更新后处理，并按名称释放本模组启用的效果。
    """
    def __init__(self):
        self.chart = None
        self.effects = None
        self.available = None
        self.applied = {}
        self.previous_camera = ()

    def clear(self):
        """
        关闭本局启用的效果并清空镜头速度取样。
        """
        if self.applied:
            post = LvComp.PostProcess
            for name in list(self.applied):
                if post and post.SetEnableByName(name, False):
                    del self.applied[name]
        self.previous_camera = ()

    def reload(self):
        """
        资源刷新后核对后处理定义和纹理连接。
        """
        self.clear()
        self.available = None

    def _register(self, post):
        """
        一次按固定顺序注册，让多种滤镜的叠加顺序与首次触发顺序无关。
        """
        self.available = set()
        existing = set(post.GetPostProcessOrder() or ())
        for definition in DEFINITIONS:
            name = definition['name']
            # 辉光与原始场景合成后再交给其余后处理，以保留后续滤镜的颜色和变形。
            index = 0 if name == BLOOM else -1
            if name not in existing and not post.AddPostProcess(definition, index):
                print("[ADRB] Could not register post process: " + name)
                continue
            self.available.add(name)

    def _apply(self, post, name, parameters):
        """
        打开本组滤镜并提交实际变化的参数，停用后释放全屏通道。
        """
        if not parameters:
            if name in self.applied and post.SetEnableByName(name, False):
                del self.applied[name]
            return
        if name not in self.available:
            return
        if name not in self.applied:
            if not post.SetEnableByName(name, True):
                self.available.discard(name)
                print("[ADRB] Could not enable post process: " + name)
                return
            self.applied[name] = {}
        cache = self.applied[name]
        for key, value in parameters:
            if cache.get(key) == value:
                continue
            if not post.SetParameter(name, key, value):
                self.available.discard(name)
                self._apply(post, name, ())
                print("[ADRB] Could not update post process: {0}.{1}".format(name, key))
                return
            cache[key] = value

    def _motion(self, run, at, camera):
        """
        将相邻帧街机镜头的平移换成当前画面上的运动模糊方向。
        """
        previous = self.previous_camera
        self.previous_camera = (run, at, camera) if camera else ()
        if not camera or not previous or run != previous[0] or not 0.0 < at - previous[1] <= 0.15:
            return 0.0, 0.0
        focus, rotation, zoom = camera
        if zoom <= 0.0:
            return 0.0, 0.0
        offset_x, offset_y = (a - b for a, b in zip(focus, previous[2][0]))
        angle = radians(rotation)
        c, s = cos(angle), sin(angle)
        scale = 0.112 / (1.5 * zoom * 60.0 * (at - previous[1]))
        dx = (c * offset_x + s * offset_y) * scale / 1.5
        dy = (s * offset_x - c * offset_y) * scale
        return max(-0.04, min(0.04, dx)), max(-0.04, min(0.04, dy))

    def update(self, view, now, camera):
        """
        依据当前本地对局取样，切曲、续关和暂停都由同一个原曲时间决定。
        """
        if not view or not view.chart or view.state['mode'] not in BOARD_MODES:
            self.clear()
            return
        if self.chart != view.chart:
            self.chart = view.chart
            self.effects = ScreenEffects(self.chart) if self.chart.screen_actions else None
            self.previous_camera = ()
        if not self.effects or not (self.effects.filters or self.effects.bloom):
            self.clear()
            return

        at = song_position(view.state, now, view.start, view.origin)
        if self.chart.path in SONG_BACKGROUNDS:
            at = min(at, SONG_BACKGROUNDS[self.chart.path][1])
        filters, bloom = self.effects.post_process_at(at)
        dx, dy = self._motion(view.state['run'], at, camera) if self.effects.motion_blur else (0.0, 0.0)
        if not filters and not bloom:
            self.clear()
            return
        post = LvComp.PostProcess
        if not post:
            return
        if self.available is None:
            self._register(post)

        width, height = LvComp.Game.GetScreenSize()
        width, height = max(1, width), max(1, height)
        pixel = (1.0 / width, 1.0 / height)
        # 几何变换先于颜色和噪声。每组滤镜共享一次全屏处理。
        weights, mask = _filter_parameters(filters, DISTORTION_FILTERS)
        self._apply(post, DISTORTION, (
            ('low', weights[:4]), ('high', weights[4:] + (at, mask)), ('view', (dx, dy) + pixel),
        ) if mask else ())
        weights, mask = _filter_parameters(filters, COLOR_FILTERS)
        self._apply(post, COLOR, (
            ('low', weights[:4]), ('high', weights[4:] + (mask,)), ('pixel', pixel),
        ) if mask else ())
        weights, mask = _filter_parameters(filters, ATMOSPHERE_FILTERS)
        self._apply(post, ATMOSPHERE, (
            ('low', weights[:4]), ('high', weights[4:]), ('time', (at, mask)),
        ) if mask else ())
        self._apply(post, BLOOM, (
            ('settings', (max(0.0, bloom[0]), max(0.0, bloom[1])) + pixel),
            ('tint', tuple(max(0.0, min(1.0, channel)) for channel in bloom[2:])),
        ) if bloom else ())
