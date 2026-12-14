# An EDID for a 1024x768 HDMI screen whose HDMI block gives this input the
# CEC physical address argv[2] (default 1.0.0.0), written to argv[1].
import sys


def block(data):
    data = bytes(data).ljust(127, b"\0")
    return data + bytes([-sum(data) % 256])


timing = bytes([
    0x64, 0x19,  # 65 MHz
    0x00, 0x40, 0x41,  # 1024 active, 320 blank
    0x00, 0x26, 0x30,  # 768 active, 38 blank
    0x18, 0x88, 0x36, 0x00,  # sync offsets and widths
    0x00, 0x00, 0x00, 0x00, 0x00, 0x1E,
])
base = (
    bytes([0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00])
    + bytes([0x4C, 0x2D, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x22])
    + bytes([0x01, 0x03, 0x80, 0x00, 0x00, 0x78, 0x0A])
    + bytes(10)  # colour characteristics
    + bytes(3)  # established timings
    + bytes([0x01, 0x01] * 8)  # no standard timings
    + timing
    + bytes([0, 0, 0, 0xFC, 0]) + b"TV\n".ljust(13, b" ")
    + bytes([0, 0, 0, 0x10, 0] + [0] * 13)
    + bytes([0, 0, 0, 0x10, 0] + [0] * 13)
    + bytes([1])  # one extension
)
a, b, c, d = (int(n, 16) for n in (sys.argv[2] if len(sys.argv) > 2 else "1.0.0.0").split("."))
hdmi = bytes([0x65, 0x03, 0x0C, 0x00, a << 4 | b, c << 4 | d])  # HDMI VSDB
cea = bytes([0x02, 0x03, 4 + len(hdmi), 0x00]) + hdmi + timing
with open(sys.argv[1], "wb") as out:
    out.write(block(base) + block(cea))
