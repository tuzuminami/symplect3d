"""Run from the repository root with python3 -m unittest scripts/test_sound_sheet.py."""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock
import wave

import cv2
import numpy as np

from scripts import sound_sheet as sheet

RATE = 48_000
ROOT = Path(__file__).resolve().parent.parent


def event(time, **changes):
    return {"time_s": time, "audio_frame": round(time * RATE), "sound": "impact_stone",
            "strength": 0.5, "size": 1.0, "gains": [0.5, 0.25], "status": "whole", **changes}


class SoundSheetTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.wav, self.json, self.out = (self.root / n for n in ("mix.wav", "events.json", "sheet.png"))

    def save(self, samples, events, width=3, **changes):
        frames, channels = samples.shape
        ints = np.rint(samples * (2 ** (8 * width - 1) - 1)).astype("<i4")
        data = ints.view(np.uint8).reshape(-1, 4)[:, :width].tobytes()
        with wave.open(str(self.wav), "wb") as stream:
            stream.setparams((channels, width, RATE, 0, "NONE", ""))
            stream.writeframes(data)
        document = {"schema_version": 1, "audio": {"sample_rate_hz": RATE, "frames": frames},
                    "events": events, **changes}
        self.json.write_text(json.dumps(document))

    def cli(self, *args):
        out, err = io.StringIO(), io.StringIO()
        with redirect_stdout(out), redirect_stderr(err):
            status = sheet.main([str(self.wav), str(self.json), str(self.out), *args])
        return status, out.getvalue(), err.getvalue()

    def reject(self, message):
        status, _, err = self.cli()
        self.assertEqual(status, 2)
        self.assertIn(message, err)
        self.assertFalse(self.out.exists())

    def reject_process(self, message, *args, wav=None, out=None):
        """Like reject, in a process of its own: a crash in OpenCV ends the whole process."""
        command = [sys.executable, str(ROOT / "scripts/sound_sheet.py"), wav or self.wav, self.json,
                   out or self.out, *args]
        done = subprocess.run(command, cwd=ROOT, capture_output=True, timeout=120)
        self.assertEqual(done.returncode, 2, done.stderr)
        self.assertIn(message, done.stderr.decode())
        self.assertNotIn("Traceback", done.stderr.decode())
        self.assertEqual(done.stdout, b"")
        self.assertEqual(list(self.root.glob("*.png")), [])

    def test_samples_keep_their_values_and_channels(self):
        samples = np.array([[0.5, -0.5], [-1.0, 1.0], [0.25, 0.0]])
        for width in (2, 3):
            self.save(samples, [], width)
            read, rate = sheet.read_wav(self.wav)
            self.assertEqual(rate, RATE)
            np.testing.assert_allclose(read, samples, atol=2.0 ** (2 - 8 * width))

    def test_marks_lie_where_the_sound_starts(self):
        # Noise from exactly the event on, silence before it.
        time = 0.6
        samples = np.zeros((RATE, 2))
        samples[round(time * RATE):] = 0.5 * np.random.default_rng(1).uniform(-1, 1, (19_200, 2))
        self.save(samples, [event(time)])
        self.assertEqual(self.cli()[0], 0)
        image = cv2.imread(str(self.out)).astype(int)
        x = sheet.LEFT + int(time * sheet.PLOT)
        is_colour = lambda c: np.abs(image - np.array(c)).max(axis=2) < 4
        # The columns of the waveforms and of the marks above them.
        blue = np.flatnonzero(is_colour(sheet.SLATE)[180:300, :].sum(axis=0) > 30)
        ember = np.flatnonzero(is_colour(sheet.EMBER)[84:154, :].any(axis=0))
        self.assertLessEqual(abs(blue.min() - x), 1)
        self.assertLessEqual(abs(ember.mean() - x), 1)
        # Close by, the wave starts at the mark as well.
        close = slice(image.shape[0] - 222, image.shape[0] - 60)
        blue = np.flatnonzero(is_colour(sheet.SLATE)[close, :].sum(axis=0) > 30)
        ember = np.flatnonzero(is_colour(sheet.EMBER)[close.start - 4:close.start, :].any(axis=0))
        self.assertGreater(len(ember), 0)
        self.assertLessEqual(abs(blue.min() - ember.mean()), 8)

    def test_spectrogram_shows_tones_at_their_frequency_and_level(self):
        hz = 43 * RATE / sheet.WINDOW  # The middle of a bin, where the window loses nothing.
        tone = 0.1 * np.sin(2 * np.pi * hz * np.arange(RATE) / RATE)
        levels = sheet.spectrogram(np.stack([tone, tone], axis=1), RATE, 100, 300)
        row, column = np.unravel_index(levels[:, 10:90].argmax(), (300, 80))
        found = np.geomspace(20_000, 50, 300)[row]
        self.assertLess(abs(found / hz - 1), 0.03)
        self.assertAlmostEqual(levels[row, column + 10], -20, delta=0.5)

    def test_spectrogram_shows_a_click_at_its_time(self):
        samples = np.zeros((RATE, 1))
        samples[36_000] = 1
        levels = sheet.spectrogram(samples, RATE, 200, 50)
        self.assertLessEqual(abs(levels.max(axis=0).argmax() - 150), 1)

    def test_numbers_go_to_loud_events_that_are_apart(self):
        events = [event(0.1, strength=0.2), event(0.5, strength=0.9), event(0.55, strength=0.8),
                  event(0.7, strength=0.35, size=4.0), event(0.9, strength=0.6),
                  event(0.25, strength=0.4),
                  event(0.3, strength=1.0, gains=[0.01, 0.01])]
        times = [e["time_s"] for e in sheet.loudest(events, 3, RATE)]
        self.assertEqual(times, [0.5, 0.7, 0.9])

    def test_events_outside_and_left_out_have_no_mark(self):
        events = [event(-1.0, status="outside", gains=[0, 0]), event(0.5),
                  event(0.6, status="over_limit", gains=[0, 0]), event(-0.01, status="cut")]
        self.save(np.full((RATE, 2), 0.1), events)
        status, out, _ = self.cli()
        self.assertEqual(status, 0)
        self.assertIn("1 of 4 events", out)

    def test_zoom_sets_the_number_of_panels(self):
        # So many panels would not fit side by side.
        events = [event(0.125 * i) for i in range(50)]
        self.save(np.full((7 * RATE, 2), 0.1), events)
        heights, lines = [], []
        for count in (0, 1, 6):
            self.assertEqual(len(sheet.loudest(events, count, RATE)), count)
            status, _, err = self.cli("--zoom", str(count))
            self.assertEqual((status, err), (0, ""))
            image = cv2.imread(str(self.out))
            heights.append(image.shape[0])
            # The lines to the panels start above the strengths.
            lines.append(int((image[81] == sheet.HAIRLINE).all(axis=1).sum()))
        self.assertLess(heights[0], heights[1])
        self.assertEqual(heights[1], heights[2])
        self.assertEqual(lines, [0, 1, 6])

    def test_output_that_is_an_input_is_refused(self):
        self.save(np.full((RATE, 2), 0.1), [event(0.5)])
        links = {"symbolic": lambda source: self.out.symlink_to(source),
                 "hard": lambda source: self.out.hardlink_to(source)}
        for source in (self.wav, self.json):
            before = source.read_bytes()
            for kind, link in links.items():
                with self.subTest(source=source.name, kind=kind):
                    link(source)
                    status, _, err = self.cli()
                    self.assertEqual(source.read_bytes(), before)
                    self.assertEqual(status, 2)
                    self.assertIn("is the input", err)
                    self.out.unlink()
        # The same file by its own name.
        self.wav = self.wav.rename(self.out)
        before = self.wav.read_bytes()
        status, _, err = self.cli()
        self.assertEqual(self.wav.read_bytes(), before)
        self.assertEqual(status, 2)
        self.assertIn("is the input", err)

    def test_silence_mono_and_no_events_can_be_drawn(self):
        for samples, events in ((np.zeros((RATE, 1)), []), (np.zeros((3, 2)), [event(0.0)])):
            self.save(samples, events)
            self.assertEqual(self.cli()[0], 0)
            self.assertEqual(cv2.imread(str(self.out)).shape[1], sheet.WIDTH)

    def test_same_input_gives_the_same_picture(self):
        self.save(np.full((RATE, 2), 0.1), [event(0.5)])
        self.cli()
        first = self.out.read_bytes()
        self.cli()
        self.assertEqual(first, self.out.read_bytes())

    def test_lists_that_do_not_fit_are_refused(self):
        samples = np.zeros((RATE, 2))
        late = event(0.5)
        late["audio_frame"] += 1
        for bad, message in (
            (late, "not the one closest"),
            (event(0.5, audio_frame=24_000.0), "not the one closest"),
            (event(1.5), "is whole"),
            (event(-0.1), "is whole"),
            (event(0.5, status="outside"), "is outside"),
            (event(0.0, status="outside"), "is outside"),
            (event(1.0, status="cut"), "is cut"),
            (event(1.0, status="over_limit"), "is over_limit"),
            (event(0.5, time_s=10**400), "out of range"),
            (event(0.5, audio_frame=10**400), "out of range"),
            (event(0.5, gains=[10**400, 0]), "out of range"),
            (event(0.5, gains=[float("inf"), 0]), "out of range"),
            (event(0.5, status=["whole"]), "known status"),
            (event(0.5, status={}), "known status"),
            (event(0.5, time_s="0.5"), "must be a number"),
            (event(0.5, strength=1.5), "out of range"),
            (event(0.5, size=0), "out of range"),
            (event(0.5, gains=[1]), "two numbers"),
            (event(0.5, gains=[1, float("nan")]), "out of range"),
            (event(0.5, status="lost"), "known status"),
            ([], "must be an object"),
        ):
            with self.subTest(message=message, bad=bad):
                self.save(samples, [bad])
                self.reject(message)
        self.save(samples, [], schema_version=2)
        self.reject("schema_version 1")
        self.save(samples, [], audio={"sample_rate_hz": RATE, "frames": RATE + 1})
        self.reject("another length")
        self.json.write_text("{")
        self.reject("invalid JSON")
        # Newer versions of Python refuse to read so many digits.
        self.json.write_text('{"schema_version": ' + "9" * 5000 + "}")
        self.reject("events.json")

    def test_broken_sounds_are_refused(self):
        self.save(np.zeros((100, 2)), [])
        data = self.wav.read_bytes()
        self.wav.write_bytes(data[:-7])
        self.reject("truncated")
        self.wav.write_bytes(b"RIFF")
        self.reject("invalid WAV")
        self.save(np.zeros((0, 2)), [])
        self.reject("expected a sound")
        self.wav.unlink()
        self.reject("mix.wav")

    def test_names_that_are_not_unicode_are_refused_without_a_crash(self):
        for name in ("\ud800", "stone \udfff"):
            # Without a picture of it as well, and for an event that is not drawn.
            for changes, args in (({}, ()), ({}, ("--zoom", "0")),
                                  ({"status": "outside", "time_s": -1, "audio_frame": -RATE}, ())):
                with self.subTest(name=ascii(name), changes=changes, args=args):
                    self.save(np.zeros((1, 1)), [event(0, sound=name, **changes)], 2)
                    self.reject_process("event 0: sound is not valid Unicode", *args)

    def test_paths_that_are_not_unicode_are_refused_without_a_crash(self):
        self.save(np.zeros((1, 1)), [event(0)], 2)
        folder = os.fsencode(self.root)
        try:
            Path(os.fsdecode(folder + b"/\xff.wav")).write_bytes(self.wav.read_bytes())
        except OSError:
            pass  # Some file systems refuse such a name. The tool must not get as far as reading.
        self.reject_process("name of the WAV file is not valid Unicode", wav=folder + b"/\xff.wav")
        self.reject_process("path of the output is not valid Unicode", out=folder + b"/\xff.png")

    def test_drawing_refuses_text_that_is_not_unicode(self):
        code = ("import numpy as np; from scripts import sound_sheet as s\n"
                "try: s.draw(np.zeros((1, 1)), 48_000, [], '\\ud800', 0)\n"
                "except ValueError as error: print(error)")
        done = subprocess.run([sys.executable, "-c", code], cwd=ROOT, capture_output=True, timeout=120)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn(b"text of the sheet is not valid Unicode", done.stdout)

    def test_other_writing_can_be_drawn(self):
        self.save(np.zeros((1, 1)), [event(0, sound="\u77f3 \U0001faa8 e\u0301\n\0")], 2)
        self.assertEqual(self.cli()[0], 0)

    def test_long_names_and_files_are_refused(self):
        longest = "x" * sheet.MAX_NAME
        self.save(np.zeros((1, 1)), [event(0, sound=longest + "x")], 2)
        self.reject("event 0: sound has more than 255 characters")
        self.save(np.zeros((1, 1)), [event(0, sound=longest)], 2)
        size = self.json.stat().st_size
        with mock.patch.object(sheet, "MAX_JSON_BYTES", size - 1):
            self.reject(f"up to {size - 1} bytes")
        wav = self.wav
        self.wav = self.root / (longest + ".wav")
        self.reject("name of the WAV file has more than 255 characters")
        self.wav = wav
        with self.assertRaisesRegex(ValueError, "more than 510 characters"):
            sheet.Sheet(10).text("x" * 511, 0, 0)
        with mock.patch.object(sheet, "MAX_JSON_BYTES", size):
            self.assertEqual(self.cli()[0], 0)

    def test_true_is_not_a_number(self):
        # One frame, which true would equal.
        audio = {"sample_rate_hz": RATE, "frames": 1}
        for changes, message in (
            ({"schema_version": True}, "schema_version 1"),
            ({"audio": {**audio, "frames": True}}, "another length"),
            ({"events": [event(0, audio_frame=False)]}, "must be a number"),
            ({"events": [event(0, time_s=False)]}, "must be a number"),
            ({"events": [event(0, gains=[True, 0])]}, "must be a number"),
        ):
            with self.subTest(changes=changes):
                self.save(np.zeros((1, 1)), **{"events": [], "width": 2, **changes})
                self.reject(message)
        with self.assertRaisesRegex(ValueError, "must be a number"):
            sheet.number(True, "x", 0, 1)
        self.assertFalse(sheet.equals(True, 1))
        self.assertTrue(sheet.equals(1, 1))

    def riff(self, bits, data, width=2, tag=1, extra=b"", before=b""):
        """Writes a mono WAV file with any number of bits and bytes."""
        layout = struct.pack("<HHIIHH", tag, 1, RATE, RATE * width, width, bits) + extra
        chunks = before + b"fmt " + struct.pack("<I", len(layout)) + layout
        chunks += b"data" + struct.pack("<I", len(data)) + data + b"\0" * (len(data) % 2)
        self.wav.write_bytes(b"RIFF" + struct.pack("<I", 4 + len(chunks)) + b"WAVE" + chunks)

    def test_bits_and_bytes_that_wave_rounds_are_refused(self):
        self.save(np.zeros((1, 1)), [], 2)
        for bits, width in ((12, 2), (15, 2), (20, 3), (23, 3), (8, 1), (32, 4)):
            with self.subTest(bits=bits):
                self.riff(bits, bytes(width), width)
                self.reject("expected 16 or 24 bits")
        self.riff(16, bytes(3))
        self.reject("within a frame")
        self.riff(24, bytes(4), 3)
        self.reject("within a frame")
        # A chunk of odd length before the format does not hide it.
        odd = b"LIST" + struct.pack("<I", 3) + b"abc\0"
        self.riff(12, bytes(2), before=odd)
        self.reject("expected 16 or 24 bits")
        for bits, width in ((16, 2), (24, 3)):
            self.riff(bits, bytes(range(1, width + 1)), width, before=odd)
            samples, rate = sheet.read_wav(self.wav)
            self.assertEqual((samples.shape, rate), ((1, 1), RATE))
            wanted = int.from_bytes(bytes(range(1, width + 1)), "little") / 2 ** (bits - 1)
            self.assertEqual(samples[0, 0], wanted)

    def test_valid_bits_of_the_extensible_format_count(self):
        # Python reads this format from 3.12 on, so look at the header alone.
        guid = struct.pack("<H", 1) + bytes.fromhex("000000001000800000aa00389b71")
        for valid in (20, 24):
            self.riff(24, bytes(6), 3, 0xFFFE, struct.pack("<HHI", 22, valid, 4) + guid)
            with open(self.wav, "rb") as stream:
                self.assertEqual(sheet.wav_layout(stream), (valid, 6))

    def test_output_must_be_a_png(self):
        self.save(np.zeros((100, 2)), [])
        self.out = self.root / "sheet.jpg"
        self.reject(".png")


if __name__ == "__main__":
    unittest.main()
