#!/usr/bin/python3
"""Write length-prefixed JPEG frames from fragmented MP4 on stdin."""

import sys

import gi

gi.require_version("Gst", "1.0")
gi.require_version("GstApp", "1.0")
from gi.repository import Gst


def main():
    Gst.init(None)
    pipeline = Gst.parse_launch(
        "fdsrc fd=0 ! qtdemux ! decodebin ! videorate drop-only=true ! video/x-raw,framerate=8/1 ! "
        "videoconvert ! videoscale add-borders=true ! video/x-raw,width=640,height=360,pixel-aspect-ratio=1/1 ! "
        "jpegenc quality=75 ! appsink name=frames emit-signals=true max-buffers=2 sync=false"
    )
    output = sys.stdout.buffer

    def write_frame(sink):
        sample = sink.emit("pull-sample")
        if sample is None:
            return Gst.FlowReturn.EOS
        buffer = sample.get_buffer()
        frame = buffer.extract_dup(0, buffer.get_size())
        try:
            output.write(len(frame).to_bytes(4, "big"))
            output.write(frame)
            output.flush()
        except BrokenPipeError:
            return Gst.FlowReturn.ERROR
        return Gst.FlowReturn.OK

    pipeline.get_by_name("frames").connect("new-sample", write_frame)
    try:
        pipeline.set_state(Gst.State.PLAYING)
        event = pipeline.get_bus().timed_pop_filtered(
            Gst.CLOCK_TIME_NONE, Gst.MessageType.ERROR | Gst.MessageType.EOS
        )
        return int(event.type != Gst.MessageType.EOS)
    finally:
        pipeline.set_state(Gst.State.NULL)


if __name__ == "__main__":
    sys.exit(main())
