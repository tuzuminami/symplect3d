#!/usr/bin/env python3
"""Draw a mix with the times of its events, to check by eye that they agree.

    python3 scripts/sound_sheet.py mix.wav events.json sheet.png

The WAV file has 16 or 24 bits and one or two channels. The JSON file is that of
examples/falling_stones.rs: an object with `schema_version` 1, `audio` with
`sample_rate_hz` and `frames`, and `events` with at least `time_s`,
`audio_frame`, `sound`, `strength`, `size`, `gains` and `status`. The sheet shows, from
top to bottom, the strength of every event, the waveform of each channel, the
spectrogram and the loudest events from close by. The tool fails if the list
does not fit the file. It cannot tell how the sound is heard.

The JSON file may have up to 64 MiB, and the names of the sounds and of the WAV
file up to 255 characters.
"""

import argparse
import json
import math
from pathlib import Path
import sys
import wave

import cv2
import numpy as np

# The palette of docs/figures/STYLE.md in BGR.
GROUND, INK, SOFT, HAIRLINE = (0xEC, 0xF2, 0xF5), (0x2C, 0x24, 0x22), (0x6A, 0x64, 0x65), (0xBB, 0xC8, 0xCF)
EMBER, SLATE, DEEP = (0x1F, 0x57, 0xC2), (0xA6, 0x6B, 0x2C), (0x45, 0x2E, 0x2B)
FACE = cv2.FontFace("sans") if hasattr(cv2, "FontFace") else None

WIDTH, LEFT, RIGHT = 1600, 96, 28
PLOT = WIDTH - LEFT - RIGHT
MAX_SECONDS = 600
MAX_EVENTS = 100_000
MAX_JSON_BYTES = 64 * 2**20
MAX_NAME = 255
MAX_TEXT = 2 * MAX_NAME  # A name and what the sheet writes beside it.
STATUSES = "whole", "cut", "outside", "over_limit"
WINDOW = 2048
LOW_HZ, HIGH_HZ, RANGE_DB = 50.0, 20_000.0, 80.0
BEFORE_S, AFTER_S = 0.010, 0.040


def check_text(words, what, longest):
    """Refuses what cannot be drawn. OpenCV crashes on a lone surrogate, which JSON and names
    of files can hold."""
    if len(words) > longest:
        raise ValueError(f"{what} has more than {longest} characters")
    try:
        words.encode("utf-8")
    except UnicodeEncodeError as error:
        raise ValueError(f"{what} is not valid Unicode: {words!a}") from error


def wav_layout(stream):
    """The valid bits of a sample and the bytes of the data, as the headers of the chunks give
    them. The module wave rounds both."""
    stream.seek(12)
    bits = None
    while len(head := stream.read(8)) == 8:
        name, size = head[:4], int.from_bytes(head[4:], "little")
        if name == b"data":
            return bits, size
        body = stream.tell()
        if name == b"fmt ":
            layout = stream.read(min(size, 20))
            # The extensible format tells the valid bits apart from those of the container.
            extensible = layout[:2] == b"\xfe\xff"
            bits = int.from_bytes(layout[18:20] if extensible else layout[14:16], "little")
        stream.seek(body + size + size % 2)
    return bits, 0


def read_wav(path):
    """Samples from -1 to 1 as [frame, channel], and the sample rate."""
    try:
        with open(path, "rb") as file, wave.open(file, "rb") as stream:
            channels, width, rate, frames = stream.getparams()[:4]
            start = file.tell()
            bits, size = wav_layout(file)
            file.seek(start)
            depth_fits = bits in (16, 24) and bits == 8 * width
            if channels not in (1, 2) or not depth_fits or not 8000 <= rate <= 192_000:
                raise ValueError(f"expected 16 or 24 bits, 1 or 2 channels and 8 to 192 kHz: {path}")
            if size % (channels * width):
                raise ValueError(f"the data ends within a frame: {path}")
            if not 0 < frames <= MAX_SECONDS * rate:
                raise ValueError(f"expected a sound of up to {MAX_SECONDS} s: {path}")
            data = stream.readframes(frames)
    except (wave.Error, EOFError) as error:
        raise ValueError(f"invalid WAV file {path}: {error}") from error
    if len(data) != frames * channels * width:
        raise ValueError(f"truncated WAV file: {path}")
    raw = np.frombuffer(data, np.uint8).reshape(-1, width)
    # The bytes become the upper ones of an i32, which keeps the sign.
    wide = np.zeros((len(raw), 4), np.uint8)
    wide[:, 4 - width:] = raw
    samples = wide.view("<i4").astype(np.float64) / 2.0**31
    return samples.reshape(frames, channels), rate


def number(value, what, low, high):
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"{what} must be a number")
    if not low <= value <= high:  # NaN fails too, and integers of any size can be compared.
        raise ValueError(f"{what} is out of range, expected {low:g} to {high:g}")
    return value


def equals(value, wanted):
    """Whether JSON gives this number. In Python, true equals 1."""
    return not isinstance(value, bool) and value == wanted


def read_events(path, frames, rate):
    """The events, after checking that they belong to a file of this length."""
    with open(path, "rb") as stream:
        text = stream.read(MAX_JSON_BYTES + 1)
    if len(text) > MAX_JSON_BYTES:
        raise ValueError(f"expected a JSON file of up to {MAX_JSON_BYTES} bytes: {path}")
    try:
        data = json.loads(text.decode("utf-8"))
    except (ValueError, RecursionError) as error:
        raise ValueError(f"invalid JSON file {path}: {error}") from error
    if not isinstance(data, dict) or not equals(data.get("schema_version"), 1):
        raise ValueError(f"expected an object with schema_version 1: {path}")
    audio, events = data.get("audio"), data.get("events")
    if not isinstance(audio, dict) or not isinstance(events, list) or len(events) > MAX_EVENTS:
        raise ValueError(f"expected audio and up to {MAX_EVENTS} events: {path}")
    if not equals(audio.get("sample_rate_hz"), rate) or not equals(audio.get("frames"), frames):
        raise ValueError(f"the events belong to a sound of another length or rate: {path}")
    for i, event in enumerate(events):
        what = f"event {i}"
        if not isinstance(event, dict):
            raise ValueError(f"{what} must be an object")
        time = number(event.get("time_s"), f"{what}: time_s", -1e6, 1e6)
        frame = number(event.get("audio_frame"), f"{what}: audio_frame", -1e12, 1e12)
        number(event.get("strength"), f"{what}: strength", 0, 1)
        number(event.get("size"), f"{what}: size", 0.25, 4)
        gains = event.get("gains")
        if not isinstance(gains, list) or len(gains) != 2:
            raise ValueError(f"{what}: gains must be two numbers")
        for gain in gains:
            number(gain, f"{what}: gains", 0, 1e12)
        if not isinstance(event.get("sound"), str) or event.get("status") not in STATUSES:
            raise ValueError(f"{what} needs a sound and a known status")
        check_text(event["sound"], f"{what}: sound", MAX_NAME)
        # Half a sample, and a little for the rounding of the decimal numbers.
        if not isinstance(frame, int) or abs(frame - time * rate) > 0.5 + 1e-6 * rate:
            raise ValueError(f"{what}: audio_frame {frame} is not the one closest to {time} s")
        # A sound that is cut or left out can start before the mix, but not after it.
        inside, status = 0 <= frame < frames, event["status"]
        if {"whole": not inside, "outside": inside}.get(status, frame >= frames):
            raise ValueError(f"{what} is {status}, which does not fit audio_frame {frame} of {frames}")
    return events


def audible(events, frames):
    """The events that start within the sound, in the order of time."""
    kept = [e for e in events if e["status"] in ("whole", "cut") and 0 <= e["audio_frame"] < frames]
    return sorted(kept, key=lambda e: e["audio_frame"])


def loudest(events, count, rate):
    """The loudest events that are at least 0.1 s apart, in the order of time."""
    chosen = []
    level = lambda e: e["strength"] * math.sqrt(e["size"]) * max(e["gains"])
    for event in sorted(events, key=level, reverse=True):
        if len(chosen) == count:
            break
        if all(abs(event["audio_frame"] - c["audio_frame"]) >= 0.1 * rate for c in chosen):
            chosen.append(event)
    return sorted(chosen, key=lambda e: e["audio_frame"])


def spectrogram(samples, rate, columns, rows):
    """Levels in dB, where a sine of full scale has 0, at log frequencies, high ones first."""
    mono = np.pad(samples.mean(axis=1), WINDOW // 2)
    window = np.hanning(WINDOW)
    centres = ((np.arange(columns) + 0.5) * len(samples) / columns).astype(int)
    bins = np.arange(WINDOW // 2 + 1)
    top = min(HIGH_HZ, rate / 2)
    wanted = np.geomspace(top, LOW_HZ, rows) * WINDOW / rate
    levels = np.empty((rows, columns))
    for x, start in enumerate(centres):  # The padding makes the centre the start.
        power = np.abs(np.fft.rfft(mono[start:start + WINDOW] * window)) / (window.sum() / 2)
        levels[:, x] = np.interp(wanted, bins, power)
    return 20 * np.log10(np.maximum(levels, 1e-10))


class Sheet:
    def __init__(self, height):
        self.image = np.full((height, WIDTH, 3), GROUND, np.uint8)

    def text(self, words, x, y, color=SOFT, size=20, align="left"):
        """Text whose baseline is at y."""
        check_text(words, "a text of the sheet", MAX_TEXT)
        if FACE is None:
            font, scale = cv2.FONT_HERSHEY_SIMPLEX, size / 34
            width = cv2.getTextSize(words, font, scale, 1)[0][0]
        else:
            width = cv2.getTextSize((WIDTH, 100), words, (0, 0), FACE, size, 400)[2]
        x -= {"left": 0, "middle": width // 2, "right": width}[align]
        if FACE is None:
            cv2.putText(self.image, words, (int(x), y), font, scale, color, 1, cv2.LINE_AA)
        else:
            cv2.putText(self.image, words, (int(x), y), color, FACE, size, 400)

    def line(self, a, b, color, width=1):
        cv2.line(self.image, a, b, color, width, cv2.LINE_8)

    def wave(self, values, box, color):
        """The range of the samples in every column. `values` run from -1 to 1 in the box."""
        x, y, w, h = box
        edges = np.linspace(0, len(values), w + 1)
        for i in range(w):
            first = min(int(edges[i]), len(values) - 1)
            part = values[first:max(math.ceil(edges[i + 1]), first + 1) + 1]
            top, low = (y + round((1 - v) / 2 * (h - 1)) for v in (part.max(), part.min()))
            self.line((x + i, top), (x + i, low), color)


def tick_step(seconds):
    return next(s for s in (0.1, 0.2, 0.5, 1, 2, 5, 10, 20, 60, 120) if seconds / s <= 12)


def draw(samples, rate, events, name, zoom=4):
    frames, channels = samples.shape
    seconds = frames / rate
    heard = audible(events, frames)
    chosen = loudest(heard, zoom, rate)
    wave_h, gap, spec_h, close_h = 120, 26, 300, 170
    lane_y, lane_h = 84, 70
    wave_y = lane_y + lane_h + gap
    spec_y = wave_y + channels * (wave_h + gap)
    axis_y = spec_y + spec_h
    close_y = axis_y + 100
    sheet = Sheet(close_y + close_h + 52 if chosen else axis_y + 64)
    at = lambda frame: LEFT + int(frame * PLOT / frames)

    sheet.text(f"{name}: {seconds:.2f} s, {rate / 1000:g} kHz, {len(heard)} of {len(events)} events"
               " start in it", LEFT, 40, INK, 24)

    # Hairlines of the numbered events run behind all panels that share the time axis.
    for event in chosen:
        x = at(event["audio_frame"])
        sheet.line((x, lane_y - 4), (x, spec_y - 1), HAIRLINE)
    sheet.text("strength", LEFT - 12, lane_y + lane_h, align="right", size=18)
    sheet.line((LEFT, lane_y + lane_h), (WIDTH - RIGHT, lane_y + lane_h), HAIRLINE)
    for event in heard:
        x = at(event["audio_frame"])
        top = lane_y + lane_h - max(round(event["strength"] * lane_h), 1)
        sheet.line((x, lane_y + lane_h), (x, top), EMBER, 2)
    for i, event in enumerate(chosen, 1):
        sheet.text(str(i), at(event["audio_frame"]), lane_y - 8, INK, 18, "middle")

    peak = max(np.abs(samples).max(), 1e-9)
    for channel in range(channels):
        y = wave_y + channel * (wave_h + gap)
        label = "mono" if channels == 1 else ("left", "right")[channel]
        sheet.text(label, LEFT - 12, y + wave_h // 2 + 6, align="right", size=18)
        sheet.wave(samples[:, channel] / peak, (LEFT, y, PLOT, wave_h), SLATE)

    levels = spectrogram(samples, rate, PLOT, spec_h)
    top_db = 10 * math.ceil(levels.max() / 10)
    share = np.clip(1 + (levels - top_db) / RANGE_DB, 0, 1)[..., None]
    sheet.image[spec_y:axis_y, LEFT:LEFT + PLOT] = np.rint(
        (1 - share) * np.array(GROUND) + share * np.array(DEEP))
    top_hz = min(HIGH_HZ, rate / 2)
    for hz, label in ((100, "100 Hz"), (1000, "1 kHz"), (10_000, "10 kHz")):
        if hz < top_hz:
            y = spec_y + round(math.log(top_hz / hz) / math.log(top_hz / LOW_HZ) * (spec_h - 1))
            sheet.line((LEFT - 6, y), (LEFT - 1, y), SOFT)
            sheet.text(label, LEFT - 12, y + 6, align="right", size=18)
    # Marks above the spectrogram leave its content visible.
    for event in heard:
        x = at(event["audio_frame"])
        sheet.line((x, spec_y - 8), (x, spec_y - 1), EMBER, 2)
    step = tick_step(seconds)
    for i in range(int(seconds / step + 1e-9) + 1):
        x = at(i * step * rate)
        sheet.line((x, axis_y), (x, axis_y + 6), SOFT)
        sheet.text(f"{i * step:g} s", x, axis_y + 26, align="middle", size=18)
    # The scale of the levels.
    scale_w, x, y = 200, WIDTH - RIGHT - 200, 26
    ramp = np.linspace(0, 1, scale_w)[None, :, None]
    sheet.image[y:y + 14, x:x + scale_w] = np.rint((1 - ramp) * np.array(GROUND) + ramp * np.array(DEEP))
    sheet.text(f"{top_db - RANGE_DB:g}", x - 8, y + 14, align="right", size=18)
    sheet.text(f"{top_db} dB", x + scale_w, y + 36, align="right", size=18)

    if chosen:
        space = 36
        width = (PLOT - space * (len(chosen) - 1)) // len(chosen)
        before, after = round(BEFORE_S * rate), round(AFTER_S * rate)
        padded = np.pad(samples, ((before, after + 1), (0, 0)))
        for i, event in enumerate(chosen):
            x, frame = LEFT + i * (width + space), event["audio_frame"]
            channel = 0 if channels == 1 or event["gains"][0] >= event["gains"][1] else 1
            part = padded[frame:frame + before + after + 1, channel]
            line = x + int(before * width / len(part))
            sheet.line((x, close_y + close_h // 2), (x + width, close_y + close_h // 2), HAIRLINE)
            sheet.line((line, close_y - 6), (line, close_y + close_h + 6), EMBER, 2)
            sheet.wave(part / max(np.abs(part).max(), 1e-9), (x, close_y, width, close_h), SLATE)
            sheet.text(f"{i + 1}  {event['sound']}", x, close_y - 16, INK, 18)
            sheet.text(f"{event['time_s']:.4f} s", line, close_y + close_h + 28, align="middle", size=18)
            sheet.text(f"+{1000 * AFTER_S:g} ms", x + width, close_y + close_h + 28, align="right", size=18)
    return sheet.image


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("wav", type=Path)
    parser.add_argument("events", type=Path)
    parser.add_argument("out", type=Path, help="PNG file to write")
    parser.add_argument("--zoom", type=int, default=4, choices=range(7), metavar="0..6",
                        help="number of events to show from close by (default: 4)")
    args = parser.parse_args(argv)
    try:
        if args.out.suffix.lower() != ".png":
            raise ValueError("the output must be a .png file")
        check_text(args.wav.name, "the name of the WAV file", MAX_NAME)
        check_text(str(args.out), "the path of the output", 4096)
        samples, rate = read_wav(args.wav)
        events = read_events(args.events, len(samples), rate)
        image = draw(samples, rate, events, args.wav.name, args.zoom)
        args.out.parent.mkdir(parents=True, exist_ok=True)
        # The file system tells whether links or spellings lead to an input.
        for source in (args.wav, args.events):
            if args.out.exists() and args.out.samefile(source):
                raise ValueError(f"the output {args.out} is the input {source}")
        args.out.write_bytes(cv2.imencode(".png", image)[1].tobytes())
    except (OSError, ValueError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 2
    print(f"{args.out}: {len(audible(events, len(samples)))} of {len(events)} events start in the sound")
    return 0


if __name__ == "__main__":
    sys.exit(main())
