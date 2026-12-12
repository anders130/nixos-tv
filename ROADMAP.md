# Roadmap

Planned work, roughly in order. Nothing here is promised.

## x86_64 (old laptop or PC)
- Aspect `pc` (graphics + VA-API, lid and power handling) for the template's PC host, and an installable x86 image (USB/SSD).
- Output selection: `tv.display.output` (connector or priority list; `null` = auto: prefer external HDMI/DP, disable the internal panel, fall back on unplug), plus a screen choice in Settings → Display with a Keep?/countdown.
- CEC on PCs where possible: auto-detect `/dev/cec*` (DP→HDMI adapters with drm_dp_cec), Pulse-Eight USB-CEC (`inputattach --pulse8-cec`), physical address from EDID. Plain laptop HDMI usually has no CEC.

## Raspberry Pi 5
- Measure on real hardware.
- Hardware HEVC decoding via the Raspberry Pi FFmpeg + mpv; check Chromium's GPU path (`tv-diag`, SwiftShader fallback).

## Known issues
- Settings screenshots after a runtime display mode change look patchy in the VM; check the Display page on real hardware.
