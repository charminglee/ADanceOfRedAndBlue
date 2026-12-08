# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-06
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
    ('artist', 'artist'),
    ('offset', 'offset'),
    ('countdownTicks', 'countdown_ticks'),
    ('separateCountdownTime', 'separate_countdown_time'),
    ('relativeTo', 'relative_to'),
    ('position', 'position'),
    ('rotation', 'rotation'),
    ('zoom', 'zoom'),
    ('playerRotationAndShake', 'player_rotation_and_shake'),
    ('pulseOnFloor', 'pulse_on_floor'),
    ('playerPulseOnFloor', 'player_pulse_on_floor'),
    ('cameraRotationTarget', 'camera_rotation_target'),
    ('cameraShakeTarget', 'camera_shake_target'),
    ('cameraPulseTarget', 'camera_pulse_target'),
    ('startCamLowVFX', 'start_cam_low_vfx'),
    ('legacyCamRelativeTo', 'legacy_cam_relative_to'),
    ('cameraSize', 'camera_size'),
    ('pulseMagnitude', 'pulse_magnitude'),
    ('followSpeedChanges', 'follow_speed_changes'),
    ('stickToFloors', 'stick_to_floors'),
)
TRACK_RANGE_FIELDS = (
    ('startTile', 'start_tile'), ('endTile', 'end_tile'), ('gapLength', 'gap_length'),
    ('duration', 'duration'), ('angleOffset', 'angle_offset'),
)
TRACK_COLOR_FIELDS = (('trackColor', 'track_color'), ('trackColorType', 'track_color_type'))
TRACK_ANIMATION_FIELDS = (
    ('trackAnimation', 'track_animation'), ('trackDisappearAnimation', 'track_disappear_animation'),
    ('beatsAhead', 'beats_ahead'), ('beatsBehind', 'beats_behind'),
)
TRACK_SINGLE_TILE = (('justThisTile', 'just_this_tile'),)
PLAYER_CAMERA_FIELDS = (('playerRoll', 'player_roll'), ('playerFovOffset', 'player_fov_offset'))
SCREEN_TIMING_FIELDS = (
    ('duration', 'duration'), ('angleOffset', 'angle_offset'), ('ease', 'ease'), ('eventTag', 'event_tag'),
)
ACTION_FIELDS = {
    'SetSpeed': (('angleOffset', 'angle_offset'),),
    'Twirl': (),
    'Checkpoint': (('tileOffset', 'tile_offset'),),
    'Pause': (('duration', 'duration'), ('countdownTicks', 'countdown_ticks')),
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
    ) + PLAYER_CAMERA_FIELDS,
    'ShakeScreen': (
        ('duration', 'duration'), ('strength', 'strength'), ('intensity', 'intensity'),
        ('fadeOut', 'fade_out'), ('angleOffset', 'angle_offset'), ('ease', 'ease'), ('eventTag', 'event_tag'),
        ('playerStrength', 'player_strength'),
    ),
    'Flash': SCREEN_TIMING_FIELDS + (
        ('plane', 'plane'), ('startColor', 'start_color'), ('startOpacity', 'start_opacity'),
        ('endColor', 'end_color'), ('endOpacity', 'end_opacity'),
    ),
    'SetFilter': SCREEN_TIMING_FIELDS + (
        ('filter', 'filter'), ('enabled', 'enabled'), ('intensity', 'intensity'), ('disableOthers', 'disable_others'),
    ),
    'Bloom': SCREEN_TIMING_FIELDS + (
        ('enabled', 'enabled'), ('threshold', 'threshold'), ('intensity', 'intensity'), ('color', 'color'),
    ),
    'PositionTrack': (
        ('positionOffset', 'position_offset'), ('relativeTo', 'relative_to'), ('rotation', 'rotation'),
        ('scale', 'scale'), ('opacity', 'opacity'), ('justThisTile', 'just_this_tile'),
        ('editorOnly', 'editor_only'), ('stickToFloors', 'stick_to_floors'),
    ),
    'MoveTrack': TRACK_RANGE_FIELDS + (
        ('positionOffset', 'position_offset'), ('rotationOffset', 'rotation_offset'),
        ('scale', 'scale'), ('opacity', 'opacity'), ('ease', 'ease'),
        ('maxVfxOnly', 'max_vfx_only'), ('eventTag', 'event_tag'),
    ),
    'ColorTrack': TRACK_COLOR_FIELDS + TRACK_SINGLE_TILE,
    'AnimateTrack': TRACK_ANIMATION_FIELDS + TRACK_SINGLE_TILE,
    'ChangeTrack': TRACK_COLOR_FIELDS + TRACK_ANIMATION_FIELDS + TRACK_SINGLE_TILE,
    'LightBridge': TRACK_RANGE_FIELDS + (('brightness', 'brightness'), ('color', 'color'), ('turnOff', 'turn_off')),
    'CollectTrack': TRACK_RANGE_FIELDS + (
        ('targetPosition', 'target_position'), ('targetTile', 'target_tile'), ('rotation', 'rotation'),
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
}
SPEED_FIELDS = {
    'bpm': ('beatsPerMinute', 'beats_per_minute'),
    'multiplier': ('bpmMultiplier', 'bpm_multiplier'),
}
BOOL_FIELDS = (
    'separate_countdown_time',
    'follow_speed_changes',
    'player_rotation_and_shake',
    'pulse_on_floor', 'player_pulse_on_floor', 'start_cam_low_vfx', 'dont_disable', 'min_vfx_only', 'fade_out',
    'execute_on_current_floor', 'ignore_input', 'just_this_tile', 'editor_only', 'stick_to_floors', 'max_vfx_only',
    'turn_off', 'enabled', 'disable_others',
)
DEPENDENCIES = ("RepeatEvents", "SetConditionalEvents", "SetInputEvent")
SCENE_TRACK_APPEAR = {0: "None", 3: "Extend", 6: "Fade"}
SCENE_TRACK_DISAPPEAR = {0: "None", 3: "Retract", 6: "Fade"}


# 直接复用模组的谱面编译器校验输出。
sys.path.insert(0, str(BP))
from adrb_scripts.lib.chart import Chart, SCREEN_EFFECT_TYPES
from adrb_scripts.modules.renderer.camera.cues import CameraTrack
from adrb_scripts.modules.renderer.board.track import TrackLayout
from adrb_scripts.modules.renderer.screen_effects import FILTERS


def _camera_dependencies(source_actions):
    """
    找出镜头和屏幕效果用到的重复、判定和输入动作。
    """
    actions = [action for action in source_actions if action.get('active') is not False]
    effects = [action for action in actions if action['eventType'] in ("MoveCamera", "ShakeScreen")]
    raw_tags = {(action['floor'], action['eventTag']) for action in effects if action.get('eventTag')}
    tags = {tag for _, raw_tag in raw_tags for tag in raw_tag.split()}
    referenced = {(floor, tag) for floor, raw_tag in raw_tags for tag in raw_tag.split()}
    referenced.update(
        (action['floor'], tag) for action in actions if action['eventType'] in SCREEN_EFFECT_TYPES
        for tag in action.get('eventTag', "").split()
    )
    selected = set()
    condition_keys = [key for key, _ in ACTION_FIELDS['SetConditionalEvents']]
    conditions = [action for action in actions if action['eventType'] == "SetConditionalEvents"]
    # 条件到下一处条件砖为止，连同仅用于结束上一段的定义一起保留。
    track_checkpoint_tags = {
        (a['floor'], a['eventTag']) for a in actions if a['eventType'] == "MoveTrack" and a.get('eventTag')
    }
    if any(
        (a['floor'], a.get('onCheckpointTag')) in track_checkpoint_tags
        or any((a['floor'], a.get(key)) in raw_tags for key in condition_keys)
        for a in conditions
    ):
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
    return selected


def _scene_track_actions(source):
    """
    将场景的轨道组件转换为外观规则和按理论进砖时刻播放的谱面动作。
    """
    last = len(source['angleData'])
    changes = {}
    tracks = []
    for entry in source.get('_sceneOnlyEffects', ()):
        kind = entry['type']
        if kind not in ("ffxChangeTrack", "ffxLightBridge", "ffxDamageRat") or entry['floor'] is None:
            continue
        floor, fields = entry['floor'], entry['fields']
        if not fields['m_Enabled']:
            continue
        if kind == "ffxChangeTrack":
            changes.setdefault(floor, fields)
            continue

        # 原场景组件的作用范围含两端。先取交集，整段在轨道外时不生成动作。
        if kind == "ffxLightBridge":
            start = floor + fields['tilesAhead']
            end = start + fields['tileRange']
        else:
            end = floor - 1
            start = end - fields['floorCount']
        start, end = max(0, start), min(last, end)
        if start > end:
            continue
        action = {
            'floor': floor, 'angle_offset': fields['degreeOffset'],
            'start_tile': [start - floor, "ThisTile"], 'end_tile': [end - floor, "ThisTile"],
        }
        if kind == "ffxLightBridge":
            action.update(
                event_type="LightBridge", turn_off=bool(fields['turnOff']),
                brightness=fields['brightness'], color=fields['color']['hex'], duration=1,
            )
        else:
            target_id = str(fields['target']['pathId'])
            targets = source.get('_trackEffectTargets', {})
            if target_id not in targets:
                raise ValueError("第 {0} 砖的吸砖目标 {1} 缺少坐标定义".format(floor, target_id))
            target = targets[target_id]
            action.update(event_type="CollectTrack", target_position=target['targetPosition'], duration=fields['durationBeats'])
            if 'targetTile' in target:
                action['target_tile'] = target['targetTile']
        tracks.append(action)

    if not changes:
        return tracks

    # 场景中无显式组件的砖继承颜色和动画类型，调度拍数使用组件默认值。
    previous = (None, "None", "None", 3, 4)
    color, appear, disappear = previous[:3]
    keys = ('track_color', 'track_animation', 'track_disappear_animation', 'beats_ahead', 'beats_behind')
    for floor in range(last + 1):
        ahead, behind = 3, 4
        if floor in changes:
            fields = changes[floor]
            if fields['colorType'] != 0 or fields['pulseType'] != 0 or fields['texture']['pathId']:
                raise ValueError("第 {0} 砖的场景轨道仅支持无贴图和脉冲的单色规则".format(floor))
            color = fields['color1']['hex']
            if color == "00000000":
                color = None
            appear_id, disappear_id = fields['animationType'], fields['animationType2']
            if appear_id not in SCENE_TRACK_APPEAR or disappear_id not in SCENE_TRACK_DISAPPEAR:
                raise ValueError("第 {0} 砖的场景轨道动画未支持：{1}/{2}".format(floor, appear_id, disappear_id))
            appear, disappear = SCENE_TRACK_APPEAR[appear_id], SCENE_TRACK_DISAPPEAR[disappear_id]
            ahead = fields['tilesAhead'] if appear != "None" else 3
            behind = fields['tilesBehind'] if disappear != "None" else 4
        current = (color, appear, disappear, ahead, behind)
        if current != previous:
            action = {'floor': floor, 'event_type': "ChangeTrack"}
            action.update((key, value) for key, value, before in zip(keys, current, previous) if value != before)
            tracks.append(action)
            previous = current
    return tracks


def convert_chart(source, timed_move_track_tag=None):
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
    settings['tile_shape'] = "Long"

    # 第 11 版起由显式标志选择旧版镜头坐标规则。
    if 'version' in source_settings and source_settings['version'] < 11:
        settings['legacy_cam_relative_to'] = True

    # 装饰物碰撞触发的事件一律不导入，包括震动、镜头和轨道等所有类型。
    # 在分析依赖前剔除，避免只为这些事件保留无用的重复、判定或输入绑定。
    hitbox_tags = {
        tag for decoration in source.get('decorations', ()) if decoration.get('hitbox') == "Event"
        for tag in decoration.get('hitboxEventTag', "").split()
    }
    skipped = Counter()
    source_actions = []
    for source_action in source['actions']:
        if 'active' in source_action and source_action['active'] is False:
            continue
        if hitbox_tags.intersection(source_action.get('eventTag', "").split()):
            skipped[source_action['eventType']] += 1
            continue
        source_actions.append(source_action)

    # 由输入或判定触发的屏幕动作不可改在原曲时间轴上自动执行。
    bindings = {
        (action['floor'], action[original])
        for action in source_actions if action['eventType'] in ("SetInputEvent", "SetConditionalEvents")
        for original in (
            ('targetEventTag',) if action['eventType'] == "SetInputEvent"
            else tuple(key for key, _ in ACTION_FIELDS['SetConditionalEvents'])
        ) if action.get(original)
    }
    kept = []
    for action in source_actions:
        kind = action['eventType']
        tag = action.get('eventTag', "")
        if kind in SCREEN_EFFECT_TYPES and any(
            (action['floor'], key) in bindings for key in (tag,) + tuple(tag.split()) if key
        ):
            skipped["{0}（第 {1} 砖的输入或判定绑定）".format(kind, action['floor'])] += 1
        elif kind == "SetFilter" and action.get('filter', "Grayscale") not in FILTERS:
            skipped["SetFilter（第 {0} 砖的 {1}）".format(action['floor'], action['filter'])] += 1
        else:
            kept.append(action)

    # 保留其余事件的原始砖号、声明顺序和缺省属性。
    source_actions = kept
    dependencies = _camera_dependencies(source_actions)
    actions = []
    for source_action in source_actions:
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

    # 旧场景的地砖转镜和镜头组件按实际落砖触发。
    for entry in source.get('_sceneOnlyEffects', ()):
        kind = entry['type']
        if kind == "scrFloor":
            actions.append({
                'floor': entry['floor'],
                'event_type': "RotateCamera",
                'rotation': entry['fields']['rotatecamera'],
            })
            continue
        if kind not in ("ffxJerkCam", "ffxCamRestore", "ffxPulseMag") or entry['floor'] is None:
            continue
        fields = entry['fields']
        if not fields['m_Enabled']:
            continue
        action = {'floor': entry['floor'], 'angle_offset': fields['degreeOffset']}
        if kind == "ffxJerkCam":
            action.update(event_type="JerkCamera", size=fields['size'], should_skew_angle=bool(fields['shouldSkewAngle']))
        elif kind == "ffxCamRestore":
            action['event_type'] = "RestoreCamera"
        else:
            if fields['justOnce']:
                raise ValueError("ffxPulseMag.justOnce is not supported")
            action.update(event_type="SetCameraPulse", magnitude=fields['pulsemag'])
        actions.append(action)

    actions.extend(_scene_track_actions(source))

    # 指定标签的轨道动作改走原版按砖入场时刻调度的定时通道。
    if timed_move_track_tag:
        for action in actions:
            if action['event_type'] == "MoveTrack" and action.get('event_tag') == timed_move_track_tag:
                del action['event_tag']

    # 旧谱面用 Enabled/Disabled 表示布尔开关。
    for entry in (settings, *actions):
        for field in BOOL_FIELDS:
            if field in entry and entry[field] in ("Enabled", "Disabled"):
                entry[field] = entry[field] == "Enabled"

    data = {'angle_data': source['angleData'], 'settings': settings, 'actions': actions}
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
    lines.extend(("    },", "    'actions': ("))
    for action in data['actions']:
        lines.append("        {")
        for key, value in action.items():
            literal = json.dumps(value, ensure_ascii=False) if isinstance(value, str) else repr(value)
            lines.append("            {0!r}: {1},".format(key, literal))
        lines.append("        },")
    lines.extend(("    ),", "}", ""))
    return "\n".join(lines)


def main():
    """
    校验输入并生成可由模组读取的 Python 谱面文件。
    """
    parser = argparse.ArgumentParser(description="把带 angleData 的 JSON 谱面转换为红与蓝之舞谱面")
    parser.add_argument("source", type=Path, help="源谱面文件（.txt 或 .adofai）")
    parser.add_argument("-o", "--output", type=Path, help="目标 .py 文件，默认保存为模组目录下的同名谱面")
    parser.add_argument("--audio-segments", action="store_true", help="在新谱面中直接引用开局和检查点的音轨")
    parser.add_argument("--time-move-track-tag", help="将指定标签的 MoveTrack 改为理论进砖时刻触发")
    args = parser.parse_args()
    output = args.output or CHARTS / (args.source.stem + ".py")
    if output.suffix != ".py" or not re.fullmatch(r"[a-z][a-z0-9_]*", output.stem):
        parser.error("输出文件名须以小写字母开头，只含小写字母、数字和下划线，扩展名为 .py")
    if args.source.resolve() == output.resolve():
        parser.error("源文件和输出文件必须使用不同路径")

    # 先检查节拍、检查点和镜头。
    try:
        source = json.loads(args.source.read_text(encoding="utf-8-sig"))
        data, skipped = convert_chart(source, args.time_move_track_tag)
        chart = Chart("adrb_scripts.lib.charts." + output.stem, data)
        if chart.has_camera:
            CameraTrack(chart)
        TrackLayout(chart)
    except (OSError, KeyError, ValueError) as error:
        parser.error("{0} 的谱面读取或校验失败（{1}）".format(args.source, error))

    data['settings']['note_count'] = chart.note_count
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
