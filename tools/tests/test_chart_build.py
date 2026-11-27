import json
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import build_charts
import build_resume_audio
from convert_chart import Chart, TEMP


class ChartBuildTests(unittest.TestCase):
    def setUp(self):
        TEMP.mkdir(exist_ok=True)
        self.directory = TemporaryDirectory(dir=TEMP)
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.rp = self.root / "rp"
        self.source = self.root / "songs"
        self.source.mkdir()
        (self.source / "sample.ogg").write_bytes(b"source")
        self.chart = Chart("adrb_scripts.lib.charts.sample", {
            'angle_data': [0, 0, 0],
            'settings': {'bpm': 120, 'resume_audio': True, 'song_filename': "sample.ogg"},
            'actions': [{'floor': 1, 'event_type': "Checkpoint"}],
        })
        self.definitions = self.rp / build_charts.DEFINITIONS_PATH
        self.definitions.parent.mkdir(parents=True)
        self.base = {'adrb.count': {'sounds': [{'name': "sounds/adrb/count"}]}}
        self.definitions.write_text(json.dumps({'sound_definitions': self.base}), encoding="utf-8")
        self.slice_path = Path("sounds/adrb/sample/0.ogg")
        self.slice_sounds = {'adrb.chart.sample.0': {
            'category': "record", 'sounds': [{'name': self.slice_path.with_suffix("").as_posix()}],
        }}
        self.events = []
        for name, value in {
            'RP': self.rp, 'SOURCE_AUDIO': self.source,
            'WORLD_IDS': ("world",),
            'WORLDS': ({'id': "world", 'charts': (("Sample", self.chart.path),)},),
            'load_chart': lambda *args: self.chart,
            'build_labels': lambda: None,
            'build_tracks': lambda *args: (),
            'build_audio': self.slices,
            'build_resume_audio': self.resume,
        }.items():
            patcher = patch.object(build_charts, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)

    def slices(self, chart, ffmpeg, stage):
        self.events.append("slices")
        target = stage / self.slice_path
        target.parent.mkdir(parents=True)
        target.write_bytes(b"slice")
        return self.slice_sounds, [self.slice_path]

    def resume(self, ffmpeg, source, chart, destination):
        self.events.append("resume")
        self.assertEqual(source.read_bytes(), b"source")
        destination.mkdir(parents=True, exist_ok=True)
        for step in chart.checkpoints | {chart.first_step}:
            (destination / (str(step) + ".ogg")).write_bytes(b"rebuilt")
        return len(chart.checkpoints | {chart.first_step})

    def build(self, *args):
        with patch.object(sys, 'argv', ["build_charts.py", *args]):
            build_charts.main()

    def test_rebuild_registers_resume_and_removes_obsolete_entries(self):
        stale = self.rp / "sounds/adrb/sample/resume/99.ogg"
        stale.parent.mkdir(parents=True)
        stale.write_bytes(b"obsolete")
        old = dict(self.base, **{'adrb.resume.sample.99': {}})
        self.definitions.write_text(json.dumps({'sound_definitions': old}), encoding="utf-8")
        self.build()
        self.assertEqual(self.events, ["slices", "resume"])
        generated, outputs = build_resume_audio.audio_definitions(self.chart)
        registered = json.loads(self.definitions.read_text(encoding="utf-8"))['sound_definitions']
        self.assertEqual(registered, dict(self.base, **self.slice_sounds, **generated))
        self.assertFalse(stale.exists())
        for path in outputs:
            self.assertEqual((self.rp / path).read_bytes(), b"rebuilt")

    def test_resume_failure_does_not_publish(self):
        before = self.definitions.read_bytes()
        with patch.object(build_charts, 'build_resume_audio', side_effect=ValueError("encoding failed")):
            with self.assertRaisesRegex(ValueError, "encoding failed"):
                self.build()
        self.assertEqual(self.definitions.read_bytes(), before)
        self.assertEqual(list((self.rp / "sounds/adrb").rglob("*.ogg")), [])

    def test_tracks_only_does_not_rebuild_audio(self):
        before = self.definitions.read_bytes()
        self.build("--tracks-only")
        self.assertEqual(self.events, [])
        self.assertEqual(self.definitions.read_bytes(), before)

    def test_disabling_resume_removes_previous_resume_files(self):
        self.build()
        _, files = build_resume_audio.audio_definitions(self.chart)
        self.chart.resume_audio = False
        self.events.clear()
        self.build()
        self.assertEqual(self.events, ["slices"])
        for path in files:
            self.assertFalse((self.rp / path).exists())

    def test_standalone_publishes_audio_and_registration(self):
        with (
            patch.object(build_resume_audio, 'SOUNDS', self.rp / "sounds/adrb"),
            patch.object(build_resume_audio, 'DEFINITIONS', self.definitions),
            patch.object(build_resume_audio, 'read_chart', return_value=self.chart),
            patch.object(build_resume_audio, 'build_audio', side_effect=self.resume),
            patch.object(build_resume_audio.shutil, 'which', return_value="ffmpeg"),
            patch.object(sys, 'argv', ["build_resume_audio.py", str(self.source / "sample.ogg"), "sample.py", "sample"]),
        ):
            build_resume_audio.main()
        generated, outputs = build_resume_audio.audio_definitions(self.chart)
        actual = json.loads(self.definitions.read_text(encoding="utf-8"))['sound_definitions']
        self.assertEqual(actual, dict(self.base, **generated))
        for path in outputs:
            self.assertEqual((self.rp / path).read_bytes(), b"rebuilt")

    def test_standalone_chart_id_uses_song_name(self):
        path = self.root / "sample.py"
        path.write_text("CHART = " + repr({
            'angle_data': [0], 'settings': {'bpm': 120, 'song_filename': "sample.ogg"},
        }), encoding="utf-8")
        chart = build_resume_audio.read_chart(path, "sample")
        self.assertEqual(chart.id, "sample")
        self.assertEqual(chart.music[0][2], "adrb.chart.sample.0")

if __name__ == "__main__":
    unittest.main()
