import sys
import time

from evdev import UInput, ecodes

BUS_USB = 0x03
VENDOR = 0x1915
PRODUCT = 0x1001
KEYS = [
    ecodes.KEY_HOMEPAGE,
    ecodes.KEY_BACK,
    ecodes.KEY_POWER,
    ecodes.KEY_VOLUMEUP,
    ecodes.KEY_VOLUMEDOWN,
    ecodes.KEY_MUTE,
    ecodes.KEY_PREVIOUSSONG,
    ecodes.KEY_NEXTSONG,
    ecodes.KEY_ENTER,
    ecodes.KEY_UP,
    ecodes.KEY_DOWN,
    ecodes.KEY_LEFT,
    ecodes.KEY_RIGHT,
]


def press(device, key, seconds):
    device.write(ecodes.EV_KEY, key, 1)
    device.syn()
    time.sleep(seconds)
    device.write(ecodes.EV_KEY, key, 0)
    device.syn()


with UInput({ecodes.EV_KEY: KEYS}, name="Test Remote", vendor=VENDOR, product=PRODUCT, bustype=BUS_USB) as device:
    while True:
        with open(sys.argv[1]) as commands:
            for line in commands:
                name, seconds = line.split()
                press(device, ecodes.ecodes[name], float(seconds))
