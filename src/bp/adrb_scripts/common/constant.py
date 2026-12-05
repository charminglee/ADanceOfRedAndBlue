# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-02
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


class ClientModule(Enum):
    """
    客户端功能模块注册表。
    """
    Keymap      = ordered(("KeymapClient", MODULES_PATH + ".keymap.client"))
    Arcade      = ordered(("ArcadeClient", MODULES_PATH + ".arcade.client"))
    Renderer    = ordered(("RendererClient", MODULES_PATH + ".renderer.client"))
    Particle    = ordered(("ParticleClient", MODULES_PATH + ".particle.client"))


class ServerModule(Enum):
    """
    服务端功能模块注册表。
    """
    Arcade = ordered(("ArcadeServer", MODULES_PATH + ".arcade.server"))


class ClientEvent(StrEnum):
    """
    客户端自定义事件名称集合。
    """
    AdrbArcadeAction        = auto()
    AdrbRenderScreen        = auto()
    AdrbRenderScreenRemoved = auto()
    AdrbCameraInput         = auto()
    AdrbJudgment            = auto()
    AdrbRenderFrame         = auto()
    AdrbUIFrame             = auto()
    AdrbKeymapContext       = auto()
    AdrbKeymapInput         = auto()
    AdrbShadersReloaded     = auto()
    AdrbUIInput             = auto()
    AdrbUIAction            = auto()
    AdrbSceneFrame          = auto()


class ServerEvent(StrEnum):
    """
    服务端自定义事件名称集合。
    """
    AdrbScreenUpdate = auto()
    AdrbArcadeExit   = auto()


class ItemId(StrEnum):
    @staticmethod
    def _generate_next_value_(name, count, last_values):
        return "nuoyan:" + name.lower()

    ADRB_SCREEN_PLACER = auto()


class BlockId(StrEnum):
    @staticmethod
    def _generate_next_value_(name, count, last_values):
        return "nuoyan:" + name.lower()

    ADRB_SCREEN_ANCHOR = auto()
    ADRB_SCREEN_PART   = auto()


class EntityId(StrEnum):
    @staticmethod
    def _generate_next_value_(name, count, last_values):
        return "nuoyan:" + name.lower()


class Data(StrEnum):
    @staticmethod
    def _generate_next_value_(name, count, last_values):
        return "nuoyan:" + name.lower()

    SCREEN_STORE      = auto()
    PROGRESS_STORE    = auto()
    LAST_RUN_STORE    = auto()
    CALIBRATION_STORE = auto()
    HIT_BINDINGS_STORE = auto()


class ScreenMode(IntEnum):
    """
    着色器与联机状态共用的屏幕页面编号。
    """
    IDLE        = auto()
    SELECT      = auto()
    PLAY        = auto()
    CLEAR       = auto()
    FAIL        = auto()
    SONGS       = auto()
    CALIBRATION = auto()
    READY       = 0


class ScreenFacing(IntEnum):
    """
    六格布局使用的水平朝向。
    """
    @staticmethod
    def _generate_next_value_(name, count, last_values):
        """
        朝向序号从零开始，与旋转表和存档中的朝向一致。
        """
        return count

    NORTH   = auto()
    EAST    = auto()
    SOUTH   = auto()
    WEST    = auto()


class BeatGrade(IntEnum):
    """
    按下时的输入等级及连续失误导致的失败状态。编号同时用于屏幕标签。
    """
    @staticmethod
    def _generate_next_value_(name, count, last_values):
        """
        判定编号从零开始，与着色器标签索引一致。
        """
        return count

    NONE            = auto()
    TOO_EARLY       = auto()
    VERY_EARLY      = auto()
    EARLY_PERFECT   = auto()
    PERFECT_MINUS   = auto()
    X_PERFECT       = auto()
    PERFECT_PLUS    = auto()
    LATE_PERFECT    = auto()
    VERY_LATE       = auto()
    TOO_LATE        = auto()
    MISS            = auto()
    OVERLOAD        = auto()
    MULTIPRESS      = auto()


FAILED_GRADES = (BeatGrade.MISS, BeatGrade.OVERLOAD)
REJECTED_GRADES = (BeatGrade.TOO_EARLY, BeatGrade.TOO_LATE)
WRONG_INPUT_GRADES = REJECTED_GRADES + (BeatGrade.OVERLOAD,)


# 依次对应北、东、南、西。摄像机从正面朝向屏幕。
ORIENTATIONS = (
    (0, -1, 0),
    (1, 0, 90),
    (0, 1, 180),
    (-1, 0, -90),
)















