#!/usr/bin/env python3
"""Offline synthetic capture, decode, and recording spike for MX Linux."""

import argparse
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
import shutil
import sys
import tempfile
from pathlib import Path
from time import monotonic

try:
    import gi

    gi.require_version("Gst", "1.0")
    from gi.repository import Gst
except (ImportError, ValueError):
    sys.exit("Требуются Python GI и introspection GStreamer 1.0.")


FPS = 15
PATTERNS = ("ball", "snow", "smpte", "zone-plate")


@dataclass(frozen=True)
class Codec:
    encoder: str
    parser: str
    decoder: str
    mp4_caps: str


CODECS = {
    "h264": Codec(
        "openh264enc bitrate=1000000 gop-size=15",
        "h264parse",
        "avdec_h264 max-threads=2",
        "video/x-h264,stream-format=avc,alignment=au",
    ),
    "h265": Codec(
        "x265enc bitrate=1000 key-int-max=15 speed-preset=ultrafast "
        "tune=zerolatency option-string=pools=none:frame-threads=1",
        "h265parse",
        "avdec_h265 max-threads=2",
        "video/x-h265,stream-format=hvc1,alignment=au",
    ),
}


class PipelineError(RuntimeError):
    def __init__(self, source, message):
        super().__init__(f"{source}: {message}")
        self.source = source


class FrameCounter:
    def __init__(self, sink):
        self.count = 0
        self.first = None
        self.last_pts = None
        self.timestamps_valid = True
        sink.connect("handoff", self.on_frame)

    def on_frame(self, _sink, buffer, _pad):
        if self.first is None:
            self.first = monotonic()
        if buffer.pts == Gst.CLOCK_TIME_NONE or (
            self.last_pts is not None and buffer.pts <= self.last_pts
        ):
            self.timestamps_valid = False
        self.last_pts = buffer.pts
        self.count += 1

    def check(self, expected):
        if self.count != expected or not self.timestamps_valid:
            raise RuntimeError(
                f"Кадры: {self.count}/{expected}, монотонный PTS: {self.timestamps_valid}"
            )


def run_pipeline(pipeline, deadline):
    try:
        pipeline.set_state(Gst.State.PLAYING)
        message = pipeline.get_bus().timed_pop_filtered(
            deadline * Gst.SECOND, Gst.MessageType.ERROR | Gst.MessageType.EOS
        )
        if message is None:
            raise RuntimeError(f"Pipeline не завершился за {deadline} с")
        if message.type == Gst.MessageType.ERROR:
            error, _ = message.parse_error()
            raise PipelineError(message.src.get_name(), error.message)
    finally:
        pipeline.set_state(Gst.State.NULL)


def verify_recording(codec, path, frames, deadline):
    pipeline = Gst.parse_launch(
        f"filesrc name=source ! qtdemux ! {codec.parser} ! {codec.decoder} "
        "! fakesink name=decoded signal-handoffs=true sync=false"
    )
    pipeline.get_by_name("source").set_property("location", str(path))
    counter = FrameCounter(pipeline.get_by_name("decoded"))
    run_pipeline(pipeline, deadline)
    counter.check(frames)
    return counter.count


def capture(codec, path, size, frames, pattern, deadline, inject_failure=False):
    width, height = size
    fault = f" ! identity name=injected_fault error-after={frames // 2}" if inject_failure else ""
    pipeline = Gst.parse_launch(
        f"videotestsrc is-live=true num-buffers={frames} pattern={pattern} "
        f"! video/x-raw,format=I420,width={width},height={height},framerate={FPS}/1"
        f"{fault} ! {codec.encoder} ! {codec.parser} ! tee name=encoded "
        f"encoded. ! queue ! {codec.decoder} "
        "! fakesink name=preview signal-handoffs=true sync=false "
        f"encoded. ! queue ! {codec.mp4_caps} ! mp4mux fragment-duration=1000 "
        "! filesink name=archive sync=false"
    )
    partial = path.with_suffix(".part")
    pipeline.get_by_name("archive").set_property("location", str(partial))
    counter = FrameCounter(pipeline.get_by_name("preview"))
    started = monotonic()
    try:
        run_pipeline(pipeline, deadline)
    except PipelineError as error:
        if not inject_failure or error.source != "injected_fault":
            raise
        if not 0 < counter.count < frames:
            raise RuntimeError(f"Отказ должен прервать активный поток, кадры: {counter.count}")
        print(
            f"{path.stem}: введённый отказ после {counter.count}/{frames} декодированных кадров",
            flush=True,
        )
        return

    if inject_failure:
        raise RuntimeError("Ожидался отказ источника.")

    counter.check(frames)
    recorded = verify_recording(codec, partial, frames, deadline)
    partial.rename(path)
    first_ms = (counter.first - started) * 1000
    print(
        f"{path.stem}: preview={counter.count}, файл={recorded}, "
        f"первый декодированный кадр={first_ms:.0f} мс, {path.stat().st_size} байт",
        flush=True,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=int, default=3, metavar="N")
    parser.add_argument("--size", type=int, nargs=2, default=(640, 360), metavar=("WIDTH", "HEIGHT"))
    args = parser.parse_args()
    if not 2 <= args.seconds <= 600:
        parser.error("--seconds должно быть в диапазоне 2–600")
    if any(n < 16 or n % 2 for n in args.size) or not (
        args.size[0] <= 3840 and args.size[1] <= 2160
    ):
        parser.error("--size требует чётные размеры от 16×16 до 3840×2160")

    Gst.init(None)
    required = {
        "videotestsrc", "identity", "tee", "queue", "mp4mux", "qtdemux",
        "filesink", "filesrc", "fakesink",
    }
    for codec in CODECS.values():
        required.update((codec.encoder.split()[0], codec.decoder.split()[0], codec.parser))
    missing = sorted(name for name in required if Gst.ElementFactory.find(name) is None)
    if missing:
        sys.exit(f"Недоступны плагины GStreamer: {', '.join(missing)}")

    output = Path(tempfile.mkdtemp(prefix="vigelaris-media-"))
    frames = args.seconds * FPS
    deadline = args.seconds * 3 + 15
    print(
        f"{Gst.version_string()}, {args.size[0]}×{args.size[1]}, {FPS} FPS, "
        f"{frames} кадров на источник\nАртефакты: {output}",
        flush=True,
    )

    for label, codec in CODECS.items():
        capture(
            codec, output / f"single-{label}.mp4", args.size,
            frames, PATTERNS[0], deadline,
        )

        for scenario in ("parallel", "fault"):
            with ThreadPoolExecutor(max_workers=4) as executor:
                jobs = [
                    executor.submit(
                        capture, codec, output / f"{scenario}-{label}-{source}.mp4",
                        args.size, frames, pattern, deadline,
                        inject_failure=(scenario == "fault" and source == 1),
                    )
                    for source, pattern in enumerate(PATTERNS, start=1)
                ]
                for job in jobs:
                    job.result()

    shutil.copyfile(Path(__file__).with_name("probe.html"), output / "probe.html")
    print(f"Проба HTML video: {output / 'probe.html'}")


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, OSError) as error:
        sys.exit(str(error))
