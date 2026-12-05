# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-06
#  ⠀
# =================================================


import argparse
import importlib
import json
import math
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from convert_chart import PLAYER_CAMERA_FIELDS, TEMP, Chart, convert_chart
from adrb_scripts.modules.renderer.camera.cues import CameraTrack, REFERENCES
from adrb_scripts.modules.renderer.camera.easing import EASE_NAMES


HIT_FIELDS = {
    'ffxJerkCam': ('size', 'shouldSkewAngle'),
    'ffxCamRestore': (),
    'ffxPulseMag': ('justOnce', 'pulsemag'),
}


def camera_settings(camera):
    """
    从场景镜头读取初始尺寸、脉冲和跟随速度设置。
    """
    return {
        'zoom': 100,
        'cameraSize': round(camera.camsizenormal, 6),
        'pulseMagnitude': round(camera.pulsemagnitude, 6),
        'followSpeedChanges': bool(camera.speedAffectedByBPMChanges),
    }


def camera_action(value, floor, beat, size):
    """
    将场景中的秒和 Unity 坐标还原为文本谱面的拍数和砖距。
    """
    action = {
        'floor': floor,
        'eventType': "MoveCamera",
        'duration': round(value.duration / beat, 9),
        'angleOffset': round(value.degreeOffset, 6),
        'ease': (EASE_NAMES + ("INTERNAL_Zero", "INTERNAL_Custom"))[int(value.ease)],
        'dontDisable': bool(value.dontDisable),
        'minVfxOnly': bool(value.disableIfMaxFx),
        'eventTag': "",
    }
    if value.positionUsed:
        action['position'] = [
            None if math.isnan(axis) else round(axis / size, 6)
            for axis in (value.targetPos.x, value.targetPos.y)
        ]
    if value.rotationUsed:
        action['rotation'] = round(value.targetRot, 6)
    if value.zoomUsed:
        action['zoom'] = round(value.targetZoom * 100, 6)
    if value.movementTypeUsed:
        action['relativeTo'] = REFERENCES[int(value.movementType)]
    return action


def scene_world_origin(transform):
    """
    沿 Unity Transform 父链组合缩放、四元数旋转和平移。
    """
    x, y, z = 0.0, 0.0, 0.0
    while transform:
        position, rotation, scale = transform.m_LocalPosition, transform.m_LocalRotation, transform.m_LocalScale
        x, y, z = x * scale.x, y * scale.y, z * scale.z
        u = rotation.y * z - rotation.z * y
        v = rotation.z * x - rotation.x * z
        w = rotation.x * y - rotation.y * x
        x = position.x + x + 2 * (rotation.w * u + rotation.y * w - rotation.z * v)
        y = position.y + y + 2 * (rotation.w * v + rotation.z * u - rotation.x * w)
        z = position.z + z + 2 * (rotation.w * w + rotation.x * v - rotation.y * u)
        parent = transform.m_Father
        transform = parent.deref_parse_as_object() if parent else None
    return x, y


def import_parameters(chart, env):
    """
    从场景恢复倒数、镜头和吸砖目标，保留其他谱面内容。
    """
    # 先读脚本名，只解析倒数、镜头与地砖目标所需的组件。
    components = {}
    kinds = {"scrFloor", "scrConductor", "scrCamera", "ffxCameraPlus", "ffxDamageRat"} | set(HIT_FIELDS)
    for obj in env.objects:
        if obj.class_id != 114:
            continue
        head = obj.parse_monobehaviour_head()
        script = head.m_Script.deref_parse_as_object()
        if script.m_ClassName in kinds:
            components[obj.path_id] = (script.m_ClassName, obj.read())
    camera, = [value for kind, value in components.values() if kind == "scrCamera"]
    conductor, = [value for kind, value in components.values() if kind == "scrConductor"]
    floors = sorted(
        (value for kind, value in components.values() if kind == "scrFloor"), key=lambda value: value.seqID,
    )
    if [floor.seqID for floor in floors] != list(range(len(chart['angleData']) + 1)):
        raise ValueError("场景砖号与源谱面不一致")
    for floor, angle in zip(floors, chart['angleData']):
        expected = (90 - math.degrees(floor.exitangle)) % 360
        if abs((expected - angle + 180) % 360 - 180) > 0.001:
            raise ValueError("第 {0} 砖与场景角度不一致".format(floor.seqID))
    if conductor.countdownSpeedMultiplier != 1:
        raise ValueError("暂不支持非默认倒数速度")

    # 只从真实参数赋值，重复导入不会对已换算的位置或时长再次做除法。
    settings = chart['settings']
    settings.update(camera_settings(camera))
    settings.update({
        'bpm': round(conductor.bpm, 6),
        'offset': round(conductor.addoffset * 1000, 6),
        'countdownTicks': conductor.countdownTicks,
        'separateCountdownTime': bool(conductor.separateCountdownTime),
    })
    by_object = {floor.m_GameObject.path_id: floor for floor in floors}
    size = 1.5 if settings.get('tileShape') == "Long" else 1.0

    # 目标坐标以首砖为原点，输出为换算后的绝对棋盘位置。
    targets = {
        value.target for kind, value in components.values()
        if kind == "ffxDamageRat" and value.m_Enabled and value.m_GameObject.path_id in by_object
    }
    if targets:
        first_object = floors[0].m_GameObject.deref_parse_as_object()
        first_components = (entry.component.deref() for entry in first_object.m_Component)
        origin = scene_world_origin(next(entry for entry in first_components if entry.class_id == 4).read())
        locations = chart.setdefault('_trackEffectTargets', {})
        for target in sorted(targets, key=lambda item: item.path_id):
            point = scene_world_origin(target.deref_parse_as_object())
            locations[str(target.path_id)] = {
                'targetPosition': [round((axis - start) / size, 6) for axis, start in zip(point, origin)],
            }
    cameras = []
    archived = [
        entry for entry in chart['_sceneOnlyEffects']
        if entry['type'] not in HIT_FIELDS and entry['type'] != "scrFloor"
    ]
    old_hits = {entry['pathId']: entry for entry in chart['_sceneOnlyEffects'] if entry['type'] in HIT_FIELDS}
    for order, (path_id, (kind, value)) in enumerate(components.items()):
        game_object = value.m_GameObject.path_id
        if kind == "scrFloor" and value.rotatecamera:
            archived.append({
                'type': kind,
                'pathId': path_id,
                'gameObjectId': game_object,
                'floor': value.seqID,
                'order': order,
                'fields': {'rotatecamera': value.rotatecamera},
            })
        if kind not in ("ffxCameraPlus", *HIT_FIELDS) or game_object not in by_object:
            continue
        floor = by_object[game_object]
        if kind == "ffxCameraPlus":
            beat = 60.0 / (conductor.bpm * floor.speed)
            cameras.append(camera_action(value, floor.seqID, beat, size))
        else:
            # 旧镜头组件仍走转换器的按实际落砖触发通道。
            entry = old_hits[path_id] if path_id in old_hits else {
                'type': kind, 'pathId': path_id, 'gameObjectId': game_object,
                'floor': floor.seqID, 'order': order, 'fields': {},
            }
            for field in ('m_Enabled', 'degreeOffset') + HIT_FIELDS[kind]:
                entry['fields'][field] = vars(value)[field]
            archived.append(entry)
    # 原地替换镜头槽位，保留同砖闪光等动作原有的先后顺序。
    cameras.sort(key=lambda action: action['floor'])
    slots = [index for index, action in enumerate(chart['actions']) if action['eventType'] == "MoveCamera"]
    if len(slots) != len(cameras):
        raise ValueError("场景镜头数量与源谱面不一致")
    for index, action in zip(slots, cameras):
        previous = chart['actions'][index]
        if previous['floor'] != action['floor']:
            raise ValueError("场景镜头砖号与源谱面不一致")
        # 玩家镜头由模组谱师编排，场景只提供街机镜头参数。
        action.update((field, previous[field]) for field, _ in PLAYER_CAMERA_FIELDS if field in previous)
        chart['actions'][index] = action
    chart['_sceneOnlyEffects'] = sorted(archived, key=lambda entry: entry['order'])
    # 使用运行时编译检查恢复后的节拍和镜头参数。
    data, _ = convert_chart(chart)
    CameraTrack(Chart("adrb_scripts.lib.charts.scene_import", data))


def main():
    """
    从源谱面记录的 Unity 场景恢复参数，全部校验后发布。
    """
    parser = argparse.ArgumentParser(description="从原版 Unity 场景重新导入倒数、镜头参数和吸砖目标")
    parser.add_argument("game_data", type=Path, help="游戏的 A Dance of Fire and Ice_Data 目录")
    parser.add_argument("charts", nargs="+", type=Path, help="带 _source.serializedScene 的源谱面 TXT")
    parser.add_argument("--unity-libs", type=Path, required=True, help="UnityPy 及其依赖目录")
    parser.add_argument("--typetree-libs", type=Path, required=True, help="TypeTreeGeneratorAPI 目录")
    parser.add_argument("--output-dir", type=Path, help="输出到指定目录，省略时更新源文件")
    args = parser.parse_args()
    sys.path[:0] = [str(args.unity_libs.resolve()), str(args.typetree_libs.resolve())]
    import UnityPy
    from UnityPy.files.ObjectReader import ObjectReader
    from UnityPy.helpers.TypeTreeGenerator import TypeTreeGenerator
    # 本项目使用的 UnityPy 包缺少该反射名称，在当前进程内补齐，不修改依赖文件。
    importlib.import_module("UnityPy.files.SerializedFile").ObjectReader = ObjectReader

    TEMP.mkdir(exist_ok=True)
    with TemporaryDirectory(prefix="scene-parameters-", dir=TEMP) as directory:
        outputs = []
        for index, path in enumerate(args.charts):
            content = path.read_text(encoding="utf-8-sig")
            chart = json.loads(content)
            env = UnityPy.load(str(args.game_data / chart['_source']['serializedScene']))
            generator = TypeTreeGenerator(next(iter(env.files.values())).unity_version)
            generator.load_local_dll_folder(str(args.game_data / "Managed"))
            env.typetree_generator = generator
            import_parameters(chart, env)
            target = args.output_dir / path.name if args.output_dir else path
            staged = Path(directory) / (str(index) + ".txt")
            # 已修复源文件保持原排版；只有参数实际变化时才重新序列化。
            output = content if json.loads(content) == chart else json.dumps(chart, ensure_ascii=False, indent=4) + "\n"
            staged.write_text(output, encoding="utf-8")
            outputs.append((staged, target))
        for staged, target in outputs:
            target.parent.mkdir(parents=True, exist_ok=True)
            staged.replace(target)
    print("已从原版场景导入 {0} 张谱面的倒数、镜头和地砖目标参数。".format(len(outputs)))


if __name__ == "__main__":
    main()
