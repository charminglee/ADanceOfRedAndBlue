import sys
import unittest
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from import_scene_parameters import camera_action, camera_settings


class SceneParameterTests(unittest.TestCase):
    def test_scene_camera_units_and_initial_parameters(self):
        value = SimpleNamespace(
            duration=1.5, degreeOffset=0, ease=1, dontDisable=False, disableIfMaxFx=False,
            positionUsed=True, targetPos=SimpleNamespace(x=3, y=float("nan")),
            rotationUsed=True, targetRot=90, zoomUsed=True, targetZoom=0.75,
            movementTypeUsed=True, movementType=1,
        )
        action = camera_action(value, 12, 0.3, 1.5)
        self.assertEqual(action['duration'], 5)
        self.assertEqual(action['position'], [2, None])
        self.assertEqual(action['zoom'], 75)
        self.assertEqual(action['relativeTo'], "Tile")
        camera = SimpleNamespace(camsizenormal=7, pulsemagnitude=0.4, speedAffectedByBPMChanges=True)
        self.assertEqual(camera_settings(camera), {
            'zoom': 100, 'cameraSize': 7, 'pulseMagnitude': 0.4, 'followSpeedChanges': True,
        })


if __name__ == "__main__":
    unittest.main()
