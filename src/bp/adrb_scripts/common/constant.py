# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


from ..nuoyanlib.common.enum import StrEnum, auto, IntEnum, Enum, ordered


MOD_NAME = "ADanceOfRedAndBlue"
CLIENT_SYSTEM_NAME = "MainClientSystem"
CLIENT_SYSTEM_PATH = "adrb_scripts.main_client"
SERVER_SYSTEM_NAME = "MainServerSystem"
SERVER_SYSTEM_PATH = "adrb_scripts.main_server"
MODULES_PATH = "adrb_scripts.modules"
UI_CLS_PATH = "adrb_scripts.ui"


SCREEN_ANCHOR = "nuoyan:adrb_screen_anchor"
SCREEN_RANGE = 16.0
COUNT_IN = 4


class ScreenMode(IntEnum):
    """
    着色器与联机状态共用的屏幕页面编号。
    """
    IDLE = auto()
    SELECT = auto()
    PLAY = auto()
    CLEAR = auto()
    FAIL = auto()


class ClientModule(Enum):
    """
    客户端功能模块注册表。
    """
    Arcade = ordered(("ArcadeClient", MODULES_PATH + ".arcade.client"))
    Renderer = ordered(("RendererClient", MODULES_PATH + ".renderer.client"))


class ServerModule(Enum):
    """
    服务端功能模块注册表。
    """
    Arcade = ordered(("ArcadeServer", MODULES_PATH + ".arcade.server"))


class ClientEvent(StrEnum):
    """
    客户端自定义事件名称集合。
    """
    AdrbArcadeAction = auto()


class ServerEvent(StrEnum):
    """
    服务端自定义事件名称集合。
    """
    AdrbScreenUpdate = auto()


class RenderEvent(StrEnum):
    """
    ArcadeClient 与 RendererClient 的同端事件。
    """
    AdrbChartReady = auto()
    AdrbRenderScreen = auto()
    AdrbRenderScreenRemoved = auto()
    AdrbLocalJudgment = auto()
    AdrbRenderFrame = auto()
    AdrbVisibleScreens = auto()
