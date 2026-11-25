# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


import argparse
import json
import re
import sys
from collections import Counter
from pathlib import Path
from tempfile import TemporaryDirectory


ROOT = Path(__file__).resolve().parents[1]
BP = ROOT / "src" / "bp"
CHARTS = BP / "adrb_scripts" / "lib" / "charts"
TEMP = ROOT / ".tmp"
SETTING_FIELDS = (
    ('offset', 'offset'),
    ('countdownTicks', 'countdown_ticks'),
    ('relativeTo', 'relative_to'),
    ('position', 'position'),
    ('rotation', 'rotation'),
    ('zoom', 'zoom'),
    ('pulseOnFloor', 'pulse_on_floor'),
    ('startCamLowVFX', 'start_cam_low_vfx'),
    ('legacyCamRelativeTo', 'legacy_cam_relative_to'),
    ('tileShape', 'tile_shape'),
)
ACTION_FIELDS = {
    'SetSpeed': (('angleOffset', 'angle_offset'),),
    'Twirl': (),
    'Checkpoint': (('tileOffset', 'tile_offset'),),
    'Pause': (('duration', 'duration'), ('countdownTicks', 'countdown_ticks')),
    'Hold': (('duration', 'duration'),),
    'MoveCamera': (
        ('duration', 'duration'),
        ('relativeTo', 'relative_to'),
        ('position', 'position'),
        ('rotation', 'rotation'),
        ('zoom', 'zoom'),
        ('angleOffset', 'angle_offset'),
        ('ease', 'ease'),
        ('dontDisable', 'dont_disable'),
        ('minVfxOnly', 'min_vfx_only'),
        ('eventTag', 'event_tag'),
    ),
    'ShakeScreen': (
        ('duration', 'duration'), ('strength', 'strength'), ('intensity', 'intensity'),
        ('fadeOut', 'fade_out'), ('angleOffset', 'angle_offset'), ('ease', 'ease'), ('eventTag', 'event_tag'),
    ),
    'RepeatEvents': (
        ('repeatType', 'repeat_type'), ('repetitions', 'repetitions'), ('floorCount', 'floor_count'),
        ('interval', 'interval'), ('gapLength', 'gap_length'), ('executeOnCurrentFloor', 'execute_on_current_floor'),
        ('tag', 'tag'),
    ),
    'SetConditionalEvents': (
        ('perfectTag', 'perfect_tag'), ('hitTag', 'hit_tag'), ('earlyPerfectTag', 'early_perfect_tag'),
        ('latePerfectTag', 'late_perfect_tag'), ('barelyTag', 'barely_tag'), ('veryEarlyTag', 'very_early_tag'),
        ('veryLateTag', 'very_late_tag'), ('missTag', 'miss_tag'), ('tooEarlyTag', 'too_early_tag'),
        ('tooLateTag', 'too_late_tag'), ('lossTag', 'loss_tag'), ('onCheckpointTag', 'on_checkpoint_tag'),
    ),
    'SetInputEvent': (
        ('target', 'target'), ('state', 'state'), ('targetEventTag', 'target_event_tag'),
        ('ignoreInput', 'ignore_input'), ('angleOffset', 'angle_offset'),
    ),
    'MoveDecorations': (
        ('tag', 'tag'), ('eventTag', 'event_tag'), ('duration', 'duration'), ('angleOffset', 'angle_offset'),
        ('ease', 'ease'), ('relativeTo', 'relative_to'), ('positionOffset', 'position_offset'),
        ('pivotOffset', 'pivot_offset'), ('rotation', 'rotation'), ('scale', 'scale'),
        ('parallax', 'parallax'), ('parallaxOffset', 'parallax_offset'),
    ),
}
SPEED_FIELDS = {
    'bpm': ('beatsPerMinute', 'beats_per_minute'),
    'multiplier': ('bpmMultiplier', 'bpm_multiplier'),
}
CAMERA_BOOL_FIELDS = (
    'pulse_on_floor', 'start_cam_low_vfx', 'dont_disable', 'min_vfx_only', 'fade_out',
    'execute_on_current_floor', 'ignore_input', 'lock_rotation', 'lock_scale',
)
DEPENDENCIES = ("RepeatEvents", "SetConditionalEvents", "SetInputEvent", "MoveDecorations")
DECORATION_FIELDS = (
    ('tag', 'tag'), ('hitboxEventTag', 'hitbox_event_tag'), ('hitboxDecoTag', 'hitbox_deco_tag'),
    ('hitboxDetectTarget', 'hitbox_detect_target'), ('hitboxTargetPlanet', 'hitbox_target_planet'),
    ('hitboxTriggerType', 'hitbox_trigger_type'), ('hitboxRepeatInterval', 'hitbox_repeat_interval'),
    ('failHitboxType', 'fail_hitbox_type'), ('failHitboxScale', 'fail_hitbox_scale'),
    ('failHitboxOffset', 'fail_hitbox_offset'), ('failHitboxRotation', 'fail_hitbox_rotation'),
    ('relativeTo', 'relative_to'), ('position', 'position'), ('pivotOffset', 'pivot_offset'),
    ('rotation', 'rotation'), ('scale', 'scale'), ('scaleMultiplier', 'scale_multiplier'),
    ('parallax', 'parallax'), ('parallaxOffset', 'parallax_offset'),
    ('lockRotation', 'lock_rotation'), ('lockScale', 'lock_scale'),
)


# 直接复用模组的谱面编译器校验输出。
sys.path.insert(0, str(BP))
from adrb_scripts.lib.chart import Chart
from adrb_scripts.modules.renderer.camera.cues import CameraTrack, tile_size
from adrb_scripts.modules.renderer.camera.hitboxes import CameraHitboxes


def _camera_dependencies(source, source_dir):
    """
    找出镜头标签用到的触发器、碰撞体和它们的移动动作。
    """
    actions = [action for action in source['actions'] if action.get('active') is not False]
    effects = [action for action in actions if action['eventType'] in ("MoveCamera", "ShakeScreen")]
    moves = [action for action in actions if action['eventType'] == "MoveDecorations"]
    specs = [
        item for item in source.get('decorations', ()) if item.get('active') is not False
        and item['eventType'] == "AddDecoration" and item.get('hitbox') not in (None, "None", 0)
    ]
    selected = set()
    # 装饰移动也可由碰撞触发，直到找齐能影响这些碰撞体的依赖。
    while True:
        tags = {tag for action in effects for tag in action.get('eventTag', "").split()}
        triggers = {
            id(item) for item in specs
            if item['hitbox'] in ("Event", 2) and tags.intersection(item.get('hitboxEventTag', "").split())
        }
        targets = {
            tag for item in specs if id(item) in triggers and item.get('hitboxDetectTarget') in ("Decoration", 1)
            for tag in item.get('hitboxDecoTag', "").split()
        }
        boxes = [item for item in specs if id(item) in triggers or targets.intersection(item.get('tag', "").split())]
        box_tags = {tag for item in boxes for tag in item.get('tag', "").split()}
        found = [action for action in moves if id(action) not in selected and box_tags.intersection(action['tag'].split())]
        if not found:
            break
        effects.extend(found)
        selected.update(id(action) for action in found)

    decorations = []
    width = tile_size(source['settings'].get('tileShape', "Long"))
    for item in boxes:
        pixels = item.get('originalSize', (0, 0))
        image = item.get('decorationImage', "")
        if min(pixels) <= 0 and source_dir and image and not image.startswith("prefab:"):
            path = (source_dir / image).resolve()
            if source_dir in path.parents and path.is_file():
                from PIL import Image
                with Image.open(path) as sprite:
                    pixels = sprite.size
        if min(pixels) <= 0:
            raise ValueError("镜头碰撞体 {0!r} 需要有效的 originalSize 或可读取的图片".format(image))
        spec = {
            'floor': max(0, item.get('floor', 0)),
            'size': [axis / (100.0 * width) for axis in pixels],
        }
        spec.update((target, item[key]) for key, target in DECORATION_FIELDS if key in item)
        if id(item) not in triggers:
            spec.pop('hitbox_event_tag', None)
        decorations.append(spec)

    # 只编译会影响镜头和这些碰撞体的动作。
    raw_tags = {(action['floor'], action['eventTag']) for action in effects if action.get('eventTag')}
    tags = {tag for _, raw_tag in raw_tags for tag in raw_tag.split()}
    referenced = {(floor, tag) for floor, raw_tag in raw_tags for tag in raw_tag.split()}
    condition_keys = [key for key, _ in ACTION_FIELDS['SetConditionalEvents']]
    conditions = [action for action in actions if action['eventType'] == "SetConditionalEvents"]
    # 条件到下一处条件砖为止，连同仅用于结束上一段的定义一起保留。
    if any((action['floor'], action.get(key)) in raw_tags for action in conditions for key in condition_keys):
        selected.update(id(action) for action in conditions)
    input_bindings = {
        (action['target'], action['state']) for action in actions
        if action['eventType'] == "SetInputEvent" and action.get('targetEventTag') in tags
    }
    for action in actions:
        kind = action['eventType']
        if kind == "SetInputEvent" and (action['target'], action['state']) in input_bindings:
            selected.add(id(action))
        elif kind == "RepeatEvents" and any(
            (action['floor'], tag) in referenced for tag in action.get('tag', "").split()
        ):
            selected.add(id(action))
    return selected, decorations


def convert_chart(source, source_dir=None):
    """
    取出模组使用的角度、音频设置、镜头和动作。
    """
    source_settings = source['settings']
    if 'pitch' in source_settings and source_settings['pitch'] != 100:
        raise ValueError("模组只支持 100% 的歌曲播放速度")
    settings = {
        'bpm': source_settings['bpm'],
        'song_filename': source_settings['songFilename'],
    }
    settings.update(
        (target, source_settings[original]) for original, target in SETTING_FIELDS
        if original in source_settings
    )

    # 第 11 版起由显式标志选择旧版镜头坐标规则。
    if 'version' in source_settings and source_settings['version'] < 11:
        settings['legacy_cam_relative_to'] = True

    # 保留原始砖号、声明顺序和缺省的镜头属性。
    dependencies, decorations = _camera_dependencies(source, source_dir)
    actions = []
    skipped = Counter()
    for source_action in source['actions']:
        if 'active' in source_action and source_action['active'] is False:
            continue
        event_type = source_action['eventType']
        if event_type not in ACTION_FIELDS or (event_type in DEPENDENCIES and id(source_action) not in dependencies):
            skipped[event_type] += 1
            continue
        action = {'floor': source_action['floor'], 'event_type': event_type}
        if event_type == "SetSpeed":
            speed_type = source_action['speedType'].lower()
            original, target = SPEED_FIELDS[speed_type]
            action['speed_type'] = speed_type
            action[target] = source_action[original]
        action.update(
            (target, source_action[original]) for original, target in ACTION_FIELDS[event_type]
            if original in source_action
        )
        actions.append(action)

    # 旧谱面用 Enabled/Disabled 表示镜头开关。
    for entry in (settings, *actions, *decorations):
        for field in CAMERA_BOOL_FIELDS:
            if field in entry and entry[field] in ("Enabled", "Disabled"):
                entry[field] = entry[field] == "Enabled"

    data = {'angle_data': source['angleData'], 'settings': settings, 'actions': actions}
    if decorations:
        data['camera_decorations'] = decorations
    return data, skipped


def format_chart(data):
    """
    将谱面写成 Python 2.7 可导入的字面量。
    """
    lines = [
        "# -*- coding: utf-8 -*-",
        "# 由 tools/convert_chart.py 生成。",
        "",
        "",
        "CHART = {",
        "    'angle_data': (",
    ]
    angles = data['angle_data']
    for start in range(0, len(angles), 12):
        lines.append("        " + ", ".join(repr(angle) for angle in angles[start:start + 12]) + ",")

    # 数值列表、布尔值及空轴写出 Python 字面量，字符串保留双引号。
    lines.extend(("    ),", "    'settings': {"))
    for key, value in data['settings'].items():
        if key == "audio_segments":
            lines.append("        'audio_segments': (")
            lines.extend(
                "            ({0}, {1}),".format(step, json.dumps(sound, ensure_ascii=False))
                for step, sound in value
            )
            lines.append("        ),")
        else:
            literal = json.dumps(value, ensure_ascii=False) if isinstance(value, str) else repr(value)
            lines.append("        {0!r}: {1},".format(key, literal))
    lines.append("    },")
    for section in ('actions', 'camera_decorations'):
        if section not in data:
            continue
        lines.append("    {0!r}: (".format(section))
        for entry in data[section]:
            lines.append("        {")
            for key, value in entry.items():
                literal = json.dumps(value, ensure_ascii=False) if isinstance(value, str) else repr(value)
                lines.append("            {0!r}: {1},".format(key, literal))
            lines.append("        },")
        lines.append("    ),")
    lines.extend(("}", ""))
    return "\n".join(lines)


def main():
    """
    校验输入并生成可由模组读取的 Python 谱面文件。
    """
    parser = argparse.ArgumentParser(description="把带 angleData 的 JSON 谱面转换为红与蓝之舞谱面")
    parser.add_argument("source", type=Path, help="源谱面文件（.txt 或 .adofai）")
    parser.add_argument("-o", "--output", type=Path, help="目标 .py 文件，默认保存为模组目录下的同名谱面")
    parser.add_argument("--audio-segments", action="store_true", help="在新谱面中直接引用按砖号命名的音频切片")
    args = parser.parse_args()
    output = args.output or CHARTS / (args.source.stem + ".py")
    if output.suffix != ".py" or not re.fullmatch(r"[a-z][a-z0-9_]*", output.stem):
        parser.error("输出文件名须以小写字母开头，只含小写字母、数字和下划线，扩展名为 .py")
    if args.source.resolve() == output.resolve():
        parser.error("源文件和输出文件必须使用不同路径")

    # 先检查节拍、检查点、镜头和碰撞体。
    try:
        source = json.loads(args.source.read_text(encoding="utf-8-sig"))
        data, skipped = convert_chart(source, args.source.resolve().parent)
        chart = Chart("adrb_scripts.lib.charts." + output.stem, data)
        if chart.has_camera:
            camera = CameraTrack(chart)
            if camera.decorations:
                CameraHitboxes(camera)
    except (OSError, KeyError, ValueError) as error:
        parser.error("{0} 的谱面读取或校验失败（{1}）".format(args.source, error))

    if args.audio_segments:
        settings = data['settings']
        del settings['song_filename']
        settings['audio_segment_timing'] = "entry"
        settings['audio_segments'] = tuple((step, sound) for step, _, sound in chart.music)

    # 完成写入后再替换目标，避免留下半份谱面。
    TEMP.mkdir(exist_ok=True)
    with TemporaryDirectory(prefix="chart-convert-", dir=TEMP) as temp:
        staged = Path(temp) / output.name
        with staged.open("w", encoding="utf-8", newline="\n") as stream:
            stream.write(format_chart(data))
        staged.replace(output)
    print("已生成 {0}，共 {1} 个角度、{2} 条动作。".format(output, chart.length, len(data['actions'])))
    if skipped:
        details = "、".join("{0} ×{1}".format(kind, count) for kind, count in sorted(skipped.items()))
        print("已跳过 {0} 条模组不支持的动作（{1}）。".format(sum(skipped.values()), details))


if __name__ == "__main__":
    main()
