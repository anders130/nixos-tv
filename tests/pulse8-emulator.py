# A Pulse-Eight USB-CEC adapter on a pty, for the kernel's pulse8-cec driver
# (attached with `inputattach --pulse8-cec` on the pty's other side), on a
# CEC bus with a TV at logical address 0. Every frame the adapter transmits
# is appended to the log as "4f:82:10:00".
import os
import subprocess
import sys

START, END, ESC, OFFSET = 0xFF, 0xFE, 0xFD, 3
ACCEPTED, TRANSMIT, TRANSMIT_EOM = 0x08, 0x0B, 0x0C
SUCCEEDED, FAILED_ACK = 0x10, 0x12
FRAME_START, FRAME_DATA, FRAME_EOM = 0x05, 0x06, 0x80

ANSWERS = {
    0x15: [0x00, 0x0C],  # firmware version 12
    0x17: [0x5F, 0x00, 0x00, 0x00],  # build date
    0x19: [0x00],  # not autonomous
    0x1D: [0x00, 0x00],  # no logical address
    0x1F: [0xFF, 0xFF],  # no physical address (it does not read the EDID)
    0x21: [0x04],  # playback device
    0x25: list(b"Pulse"),  # OSD name
    0x2A: [0x00],  # no auto power on
}

log_path = sys.argv[1]
master, slave = os.openpty()
attach = subprocess.Popen(["inputattach", "--pulse8-cec", os.ttyname(slave)])


def send(*codes):
    out = [START]
    for byte in codes:
        out += [ESC, byte - OFFSET] if byte >= ESC else [byte]
    os.write(master, bytes(out + [END]))


def bus(frame):
    """The TV's answers to a frame from us; None if no one acknowledges."""
    source, destination = frame[0] >> 4, frame[0] & 0xF
    if destination == 0xF:
        return []
    if destination != 0:
        return None
    if frame[1:] == [0x8F]:  # <Give Device Power Status>
        return [[0x00 | source, 0x90, 0x00]]  # <Report Power Status> on
    return []


frame = []
message = None
while True:
    try:
        data = os.read(master, 256)
    except OSError:
        break
    for byte in data:
        if byte == START:
            message, escape = [], False
        elif message is None:
            continue
        elif byte == ESC:
            escape = True
        elif escape:
            message.append(byte + OFFSET)
            escape = False
        elif byte != END:
            message.append(byte)
        else:
            code, args = message[0], message[1:]
            message = None
            if code in ANSWERS:
                send(code, *ANSWERS[code])
                continue
            send(ACCEPTED, code)
            if code in (TRANSMIT, TRANSMIT_EOM):
                frame.append(args[0])
            if code != TRANSMIT_EOM:
                continue
            with open(log_path, "a") as log:
                log.write(":".join(f"{b:02x}" for b in frame) + "\n")
            answers = bus(frame)
            frame = []
            if answers is None:
                send(FAILED_ACK)
                continue
            send(SUCCEEDED)
            for answer in answers:
                for i, b in enumerate(answer):
                    last = FRAME_EOM if i == len(answer) - 1 else 0
                    send((FRAME_START if i == 0 else FRAME_DATA) | last, b)
attach.wait()
