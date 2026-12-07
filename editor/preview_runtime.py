# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-08
#  ⠀
# =================================================


"""
为独立的谱面预览进程提供原版 Python 模块所需的枚举和方块接口。
"""


import sys
from enum import Enum, EnumType, IntEnum, StrEnum, auto
from types import ModuleType, SimpleNamespace


class ModEnumType(EnumType):
    """
    将模组的三参数 auto 回调接到 Python 3 的四参数枚举接口。
    """
    @classmethod
    def __prepare__(mcls, name, bases):
        """
        在构造枚举时适配类内声明的编号规则。
        """
        return ModEnumNamespace(super().__prepare__(name, bases))

    def __new__(mcls, name, bases, namespace):
        return super().__new__(mcls, name, bases, namespace.members)


class ModEnumNamespace(dict):
    """
    转发枚举成员并包装显式声明的模组 auto 回调。
    """
    def __init__(self, members):
        self.members = members

    def __setitem__(self, key, value):
        if key == '_generate_next_value_':
            callback = value.__func__
            value = staticmethod(lambda name, start, count, values: callback(name, count, values))
        super().__setitem__(key, value)
        self.members[key] = value


class ModIntEnum(IntEnum, metaclass=ModEnumType):
    """
    保持模组默认枚举从 1 开始递增的规则。
    """
    @staticmethod
    def _generate_next_value_(name, count, values):
        """
        在已有编号的最大值之后分配下一项。
        """
        return max(values, default=0) + 1


class ModStrEnum(StrEnum, metaclass=ModEnumType):
    """
    保持模组字符串枚举的成员名大小写。
    """
    @staticmethod
    def _generate_next_value_(name, count, values):
        """
        使用声明中的成员名作为默认值。
        """
        return name


class UniformSink(object):
    """
    接收街机视图提交的 uniform，供编辑器读取视图的帧状态。
    """
    @staticmethod
    def SetBlockEntityExtraUniforms(anchor, index, values):  # noqa: N802
        """
        让原版街机视图保存成功提交的四组参数。
        """
        return True


def install_engine_adapters():
    """
    在预览子进程中接入 Python 2 枚举接口和无世界实例的客户端。
    """
    package = ModuleType("adrb_scripts.nuoyanlib")
    package.__path__ = []
    common = ModuleType("adrb_scripts.nuoyanlib.common")
    common.__path__ = []
    enums = ModuleType("adrb_scripts.nuoyanlib.common.enum")
    enums.IntEnum = ModIntEnum
    enums.Enum = Enum
    enums.StrEnum = ModStrEnum
    enums.auto = auto
    enums.ordered = lambda value: value
    client = ModuleType("adrb_scripts.nuoyanlib.client")
    client.LvComp = SimpleNamespace(BlockInfo=UniformSink())
    client.event = lambda **kwargs: lambda callback: callback
    package.client = client

    # 预览只调用 RendererClient 的判定分发。联网和方块实体由游戏运行时提供。
    base_client = ModuleType("adrb_scripts.modules._base.client")
    base_client.BaseClient = object
    mod = ModuleType("mod")
    mod.__path__ = []
    mod_client = ModuleType("mod.client")
    mod_client.__path__ = []
    extra_client = ModuleType("mod.client.extraClientApi")
    for module in (package, common, enums, client, base_client, mod, mod_client, extra_client):
        sys.modules[module.__name__] = module

    # 预览用原版构建脚本的编码函数，将 RGB 直接交给 GPU。
    if 'PIL' not in sys.modules:
        pillow = ModuleType("PIL")
        pillow.Image = None
        sys.modules[pillow.__name__] = pillow
