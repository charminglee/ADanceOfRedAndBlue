import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from convert_chart import ROOT, Chart, CameraTrack, convert_chart


class CameraTagTests(unittest.TestCase):
    def test_fifth_chart_group_tag_still_plays_automatically(self):
        source = json.loads((ROOT / "assets/charts/test_chart5.txt").read_text(encoding="utf-8-sig"))
        data, _ = convert_chart(source)
        track = CameraTrack(Chart("adrb_scripts.lib.charts.test_chart5", data))
        self.assertEqual(len(track.automatic), 24)
        self.assertEqual(len(track.tagged['CAMERA']), 23)
        self.assertFalse(any(cue.action.get('hitbox_trigger') for cue in track.automatic))

    def test_third_chart_collision_shakes_remain_manual(self):
        source = json.loads((ROOT / "assets/charts/test_chart3.txt").read_text(encoding="utf-8-sig"))
        data, _ = convert_chart(source, "step")
        track = CameraTrack(Chart("adrb_scripts.lib.charts.test_chart3", data))
        self.assertEqual(len(track.automatic), 3)
        collision = [cue for cues in track.tagged.values() for cue in cues if cue.action.get('hitbox_trigger')]
        self.assertEqual(len(collision), 20)
        self.assertFalse(any(cue in track.automatic for cue in collision))


if __name__ == "__main__":
    unittest.main()
