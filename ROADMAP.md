# Roadmap

Planned work, roughly in order. Nothing here is promised.

## Keyboard layouts
- Configured through Nix only (`tv.keyboard.layout`, maybe a `layouts` list); no runtime switch needed.
- `us` and `de` exist. Goal: cover many layouts generically by generating the key grid from XKB data (xkeyboard-config symbols: base and shift level of the letter and digit keys) instead of hand-written specs in `tv-keyboard/src/layout.rs`, keeping the current panel look.

## x86_64 (old laptop or PC)
- Aspect `pc` (graphics + VA-API, lid and power handling), an example host and an installable x86 image (USB/SSD).
- Output selection: `tv.display.output` (connector or priority list; `null` = auto: prefer external HDMI/DP, disable the internal panel, fall back on unplug), plus a screen choice in Settings → Display with a Keep?/countdown.
- CEC on PCs where possible: auto-detect `/dev/cec*` (DP→HDMI adapters with drm_dp_cec), Pulse-Eight USB-CEC (`inputattach --pulse8-cec`), physical address from EDID. Plain laptop HDMI usually has no CEC.

## Easier to adopt
- `nixosModules` usable without den, per-app enable options, neutral defaults (e.g. time zone).
- A flake template (Pi 5 + PC host) and a "Getting started" section.

## Raspberry Pi 5
- Measure on real hardware.
- Hardware HEVC decoding via the Raspberry Pi FFmpeg + mpv; check Chromium's GPU path (`tv-diag`, SwiftShader fallback).

## Known issues
- The `wallpaper` VM check fails.
- Settings screenshots after a runtime display mode change look patchy in the VM; check the Display page on real hardware.
