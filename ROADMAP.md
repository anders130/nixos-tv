# Roadmap

Planned work, roughly in order. Nothing here is promised.

## Raspberry Pi 5
- Measure on real hardware.
- Check hardware HEVC (`tv.raspberry.hevc.enable`: `drm-copy` or `drm`, 4K) and Chromium's GPU path (`tv-diag`, SwiftShader fallback).

## PC
- Run `tv-diag` on a real box; check suspend and resume with the remote (`tv.power.suspendAfter`), a Pulse-Eight on a TV, HDMI port changes.

## Known issues
- Settings screenshots after a runtime display mode change look patchy in the VM; check the Display page on real hardware.
