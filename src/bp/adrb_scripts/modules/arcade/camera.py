# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
管理街机游玩时的玩家摄像机，处理机位过渡、谱面联动和退出恢复。
"""


import math

from ...nuoyanlib.client import LvComp, PlrComp
from ...common.constant import ORIENTATIONS


TRANSITION_DURATION = 0.35
IDLE_RECENTER_DELAY = 1.0
ROTATION_IDLE_EPSILON = 0.05
FOV_MIN, FOV_MAX = 30.0, 110.0


def _rotation_delta(start, target):
    """
    返回各轴的最短旋转角，统一处理偏航跨过正负 180 度的情况。
    """
    return tuple((end - begin + 180.0) % 360.0 - 180.0 for begin, end in zip(start, target))


class ScreenCamera(object):
    """
    接管街机的玩家摄像机，并在渲染帧之间过渡机位。
    """
    def __init__(self):
        self.home = None
        self._original_perspective = None
        self.transition = None
        self.locked_pose = None
        self._effect_angles = (0.0, 0.0)
        self._base_fov = None
        self._applied_fov = None
        self.playing = False
        self.returning = False
        self._idle_target = None
        self._idle_rotation = None
        self._idle_since = 0.0

    def reset_idle_timer(self, now):
        """
        从当前时刻重新计算回正前的等待时间。
        """
        self._idle_since = now

    def place(self, view, playing, now, immediate=False):
        """
        移到屏幕正前方，并在游玩机位到达后锁定摄像机。
        """
        x, y, z = view.center
        nx, nz, _ = ORIENTATIONS[view.orientation]
        position = (x + nx * 2.15, y, z + nz * 2.15)
        self.playing = playing
        self.returning = False
        rotation = (0.0, float(view.yaw + 180), 0.0)
        self._idle_target = None if playing else rotation
        return self.set_pose(position, rotation, now, immediate=immediate)

    def restore(self, now):
        """
        回到进入街机前的机位，再恢复引擎对玩家视角的跟随。
        """
        if self.home is None:
            return False
        self.returning = True
        self._idle_target = None
        position, rotation = self.home
        return self.set_pose(position, rotation, now)

    def set_pose(self, position, rotation, now, immediate=False):
        """
        从当前机位过渡到目标位置和朝向，immediate 为 True 时直接落位。位置传 None 时保持当前机位。
        """
        target = (position, rotation)
        if self.transition and self.transition[1] is None:
            self.transition = (self.transition[0], None, target, immediate)
            return True
        if self._original_perspective is None:
            player_view = PlrComp.PlayerView
            perspective = player_view.GetPerspective()
            if perspective != 0 and not player_view.SetPerspective(0):
                return False
            self._original_perspective = perspective
            if perspective != 0:
                self.transition = (None, None, target, immediate)
                return True
        self.transition = (now, None, target, immediate)
        return self.update(now)

    def update(self, now):
        """
        更新机位过渡，或在菜单镜头闲置后回正朝向。
        """
        if not self.transition:
            if self._idle_target:
                return self._update_idle(now)
            return True
        started, start, (target_pos, target_rot), immediate = self.transition
        # 首次渲染回调仍能读到旧机位，留出一帧让引擎更新第一人称机位。
        if started is None:
            self.transition = (now, None, (target_pos, target_rot), immediate)
            return True
        camera = LvComp.Camera
        if start is None:
            # 原生锁定后，旋转读取仍返回分离视角的角度，因此使用已锁定的机位。
            if self.locked_pose:
                position, (pitch, yaw, roll) = self.locked_pose
                pitch_offset, roll_offset = self._effect_angles
                start = (position, (pitch + pitch_offset, yaw, roll + roll_offset))
                camera.UnLockCamera()
                self.locked_pose = None
                self._effect_angles = (0.0, 0.0)
                if not self._set_fov_effect(camera):
                    return False
            else:
                start = (camera.GetPosition(), camera.GetCameraRotation())
            if self.home is None:
                self.home = start
            camera.DepartCamera()
            started = now
            if target_pos is None:
                target_pos = start[0]
            self.transition = (started, start, (target_pos, target_rot), immediate)
        start_pos, start_rot = start
        angle_delta = _rotation_delta(start_rot, target_rot)
        if immediate or (start_pos == target_pos and not any(angle_delta)):
            progress = 1.0
        else:
            progress = min(1.0, max(0.0, (now - started) / TRANSITION_DURATION))

        if progress < 1.0:
            eased = progress * progress * (3.0 - 2.0 * progress)
            position = tuple(begin + (end - begin) * eased for begin, end in zip(start_pos, target_pos))
            rotation = tuple(begin + delta * eased for begin, delta in zip(start_rot, angle_delta))
        else:
            position, rotation = target_pos, target_rot
        if not camera.SetCameraPos(position) or not camera.SetCameraRotation(rotation):
            return False
        if progress < 1.0:
            return True

        self.transition = None
        if self.returning:
            self.release()
        elif self.playing:
            # LockCamera 的偏航零点与分离相机相差 180 度。
            if not camera.LockCamera(target_pos, (0.0, target_rot[1] - 180.0, 0.0)):
                return False
            self.locked_pose = (target_pos, target_rot)
        else:
            self._idle_rotation = target_rot
            self.reset_idle_timer(now)
        return True

    def apply_effect(self, effect, fov_scale=1.0):
        """
        在游玩机位上叠加角度偏移和视野缩放。
        """
        if not self.locked_pose:
            return True
        pitch, roll, fov_offset = effect or (0.0, 0.0, 0.0)
        camera = LvComp.Camera
        angles = (pitch, roll)
        if angles != self._effect_angles:
            position, (base_pitch, yaw, base_roll) = self.locked_pose
            if not camera.LockCamera(position, (base_pitch + pitch, yaw - 180.0, base_roll + roll)):
                return False
            self._effect_angles = angles
        return self._set_fov_effect(camera, fov_offset, fov_scale)

    def _set_fov_effect(self, camera, offset=0.0, scale=1.0):
        """
        以玩家原视野为基准合成角度偏移和落砖缩放，效果结束后还原设置。
        """
        active = offset != 0.0 or scale != 1.0
        if self._base_fov is None:
            if not active:
                return True
            self._base_fov = camera.GetFov()
            self._applied_fov = self._base_fov

        # 等比例缩放透视投影的可见范围，再换回引擎使用的视野角。
        if scale != 1.0:
            base = min(FOV_MAX, max(FOV_MIN, self._base_fov + offset))
            half_angle = math.radians(base) * 0.5
            offset = 2.0 * math.degrees(math.atan(math.tan(half_angle) * scale)) - self._base_fov

        # 引擎会忽略过小的视野差值。按 0.01 度更新，确保最后一帧写回原值。
        fov = min(FOV_MAX, max(FOV_MIN, self._base_fov + round(offset, 2)))
        if fov != self._applied_fov:
            if not camera.SetFov(fov):
                return False
            self._applied_fov = fov
        if not active:
            self._base_fov = None
            self._applied_fov = None
        return True

    def _update_idle(self, now):
        """
        在玩家停止转动镜头后恢复街机朝向。
        """
        camera = LvComp.Camera
        rotation = camera.GetCameraRotation()
        # 用上一次显著转动作为基准，细小的连续转动也能累计为活动。
        if any(abs(delta) > ROTATION_IDLE_EPSILON for delta in _rotation_delta(self._idle_rotation, rotation)):
            self._idle_rotation = rotation
            self.reset_idle_timer(now)
        if now - self._idle_since < IDLE_RECENTER_DELAY:
            return True
        if not any(abs(delta) > ROTATION_IDLE_EPSILON for delta in _rotation_delta(rotation, self._idle_target)):
            return True
        return self.set_pose(None, self._idle_target, now)

    def release(self):
        """
        立即归还相机并恢复人称，供正常过渡结束、失败或客户端销毁时使用。
        """
        if self._original_perspective is None:
            return
        if self.home is not None:
            camera = LvComp.Camera
            self._set_fov_effect(camera)
            if self.locked_pose:
                camera.UnLockCamera()
            camera.ResetCameraPos()
            camera.UnDepartCamera()
        player_view = PlrComp.PlayerView
        if player_view.GetPerspective() != self._original_perspective:
            player_view.SetPerspective(self._original_perspective)
        self._original_perspective = None
        self._idle_target = None
        self.home = None
        self.transition = None
        self.locked_pose = None
        self._effect_angles = (0.0, 0.0)
        self.playing = False
        self.returning = False
