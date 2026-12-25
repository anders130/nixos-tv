# nixos-tv

A NixOS smart-TV kiosk for Raspberry Pi (and other hosts): a remote-driven launcher, an on-screen keyboard and app tiles (YouTube, Moonfin, Moonlight, ZDF, phone mirroring, DLNA cast). MIT licensed; see `ROADMAP.md` for planned work.

## Layout

flake-parts + [den](https://github.com/denful/den), dendritic: every `.nix` file under `hosts/` and `modules/` is auto-imported (import-tree) and contributes to a named den aspect; there are no `imports` lists. `hosts/` is data, `modules/` is mechanism.

```
flake.nix            generated, do not edit (nix run .#write-flake)
outputs.nix          flake-parts + import-tree over hosts/ and modules/
hosts/
  tv-vm/             den host tv-vm (x86_64): the trial and test VM (disk, VM size, QEMU devices)
modules/
  kiosk/             aspect kiosk = cast (+ renderer), chromium (tv.chromium.flags), cursor (tv.cursor), display (tv.display.mode, tv.ui.renderLoop), keyboard (+ size, services, phone), keyring, keys, launcher (+ tiles, clock, wallpaper, theme, layout, services, rendering, lite, settings, screensaver), moonfin (tv.moonfin.environment), moonlight, mpv (tv.mpv.flags, tv.mpv.cache), phone (+ receiver), power (tv.power, tv.cec), session, sway, volume (+ cec), youtube (tv.youtube.h264Only), zdf
  apps/              tiles: moonfin, moonlight (+ settings, sway), youtube, zdf, phone (+ receiver), cast (+ renderer)
  vm/                aspects vm-display (tv.display), vm-logs (tv.vmLogs) and vm-phone
  hardware/          aspect raspberry: sd-image, Pi substituter, nixos-raspberrypi input; aspects pc (VA-API, lid, CEC adapters) and pc-image (UEFI disk image); aspect diag (tv-diag, in raspberry and pc); aspect remote (key map preset)
  network/           aspects wifi (NetworkManager profile from tv.wifi.environmentFile), ssh (tv.ssh.authorizedKeys)
  meta/flake/        flake wiring, checks, devShell, nixosModules, the tv-vm app
pkgs/                callPackage files used by modules and tests
tests/               NixOS tests (checks.x86_64-linux.*)
templates/default/   the flake template (nix flake init -t github:anders130/nixos-tv): a Pi 5 and a PC host
tv-shell/            the launcher: tv-launcherd, tv-launch, tv-home (Rust, src/) and its Quickshell UI (qml/)
tv-keyboard/         the on-screen keyboard: tv-keyboardd (Rust input method, src/) and its Quickshell panel (qml/)
```

A host selects aspects in `den.aspects.<host>.includes`. Inputs are declared next to the module that uses them (`flake-file.inputs.<name>`); after adding or changing one, run `nix run .#write-flake`. A refactor is behavior-preserving when `nix eval .#nixosConfigurations.<host>.config.system.build.toplevel.drvPath` is unchanged.

## Getting started

Start a flake of your own from the template, with a Raspberry Pi 5 host (`living-room`) and an x86_64 PC host (`pc`):

```
mkdir my-tv && cd my-tv
nix flake init -t github:anders130/nixos-tv
git init && git add .
```

- `common.nix`: what both TVs share: time zone (nixos-tv sets none, so NixOS uses UTC), the on-screen keyboard layout (`tv.keyboard.layout`), the apps on the launcher, in tile order (`tv.launcher.apps`).
- `living-room.nix`: the Pi 5 with the recommended settings (see Raspberry Pi 5). Build the SD card image with `nix build .#nixosConfigurations.living-room.config.system.build.sdImage` and write it to a card.
- `pc.nix`: an x86_64 PC or laptop (UEFI). Build its disk image with `nix build .#nixosConfigurations.pc.config.system.build.image`, write `result/nixos-tv.img` to its disk (or a USB stick) and boot it; no installer and no `hardware-configuration.nix` (see PC). Later updates: `nixos-rebuild switch --flake .#pc --target-host root@pc` (with `nixosModules.ssh`).
- The remote: both hosts use the preset for the ZhenYe remote (`nixosModules.remote`); for another one drop it and set `tv.remote` (see Remote).

To try the kiosk before installing it anywhere, see Trial VM. `checks.x86_64-linux.template` evaluates both template hosts.

## Use it in your own flake

The modules work in a plain `nixosSystem`, without den (`checks.x86_64-linux.nixos-module`).

```nix
{
  inputs.nixos-tv.url = "github:anders130/nixos-tv";
  inputs.nixos-raspberrypi.follows = "nixos-tv/nixos-raspberrypi"; # Raspberry Pi hosts only

  outputs = {nixos-tv, nixos-raspberrypi, ...}: {
    nixosConfigurations.living-room = nixos-raspberrypi.lib.nixosSystem {
      specialArgs = {inherit nixos-raspberrypi;};
      modules = [
        nixos-tv.nixosModules.default    # the kiosk
        nixos-tv.nixosModules.raspberry  # sd-image, tv-diag
        nixos-tv.nixosModules.remote     # key map preset for the ZhenYe remote (or set tv.remote)
        nixos-raspberrypi.nixosModules.raspberry-pi-5.base
        nixos-raspberrypi.nixosModules.raspberry-pi-5.display-vc4
        ({config, ...}: {
          tv.launcher.apps = with config.tv.apps; [youtube moonfin cast]; # tiles, in this order
          tv.volume.mode = "cec";
          system.stateVersion = "26.11";
        })
      ];
    };
  };
}
```

`nixosModules`: `default` (the kiosk: launcher, keyboard, every tile), `raspberry` (nixos-raspberrypi's sd-image plus `tv-diag`; for hosts built with nixos-raspberrypi's `lib.nixosSystem`), `pc` (an x86_64 PC or laptop plus `tv-diag`, see PC), `pc-image` (its disk as a UEFI image, see PC), `remote` (the key map of one remote, see Remote), `wifi` (a declarative Wi-Fi profile from `tv.wifi.environmentFile`, a file with `WIFI_SSID=` and `WIFI_PSK=` lines kept out of the Nix store, e.g. a sops-nix or agenix template), `ssh` (OpenSSH for root with `tv.ssh.authorizedKeys` only; empty, the default, means no SSH).

### Out-of-tree apps

Apps that live in other repositories plug in through `tv.apps.<id>` (the same option the built-in tiles use; see Launcher): a NixOS module of their own defines the tile and its command, the host lists it in `tv.launcher.apps` like a built-in app, and can use `tv.ui.environment` (Qt Quick settings) and `tv-home` (back to the launcher):

```nix
{config, lib, pkgs, ...}: {
  tv.apps.my-app = {
    name = "My App";
    color = "#3b82f6";
    icon = "${pkgs.my-app}/share/icons/hicolor/256x256/apps/my-app.png";
    command = "exec env ${lib.escapeShellArgs (lib.mapAttrsToList (n: v: "${n}=${v}") config.tv.ui.environment)} ${lib.getExe pkgs.my-app}";
  };
}
```

## Remote

Remote: ZhenYe Tech BLE Remote Keyboard (USB 1915:1001). Preset aspect `remote` (`modules/hardware/remote.nix`, `nixosModules.remote`); any other remote works by setting `tv.remote` (key names and the dongle's USB id).

| Button | Linux key | TV behaviour |
| --- | --- | --- |
| Home | KEY_HOMEPAGE | Home (closes the running app; sway binds XF86HomePage) |
| Back | KEY_BACK | tap: Escape/back; hold 800 ms: Home |
| OK | KEY_SELECT | Enter (udev hwdb remap, HID usage c0041) |
| Arrows | KEY_UP/DOWN/LEFT/RIGHT | passed through |
| Volume up/down | KEY_VOLUMEUP/KEY_VOLUMEDOWN | TV or audio system volume over HDMI-CEC (Pi), PipeWire volume (VM); see Volume |
| Power | KEY_POWER | tap: standby / wake; hold 800 ms: the power menu (keyd turns the hold into KEY_WAKEUP; logind ignores the key); see Power |
| Menu, Voice, media | KEY_COMPOSE, KEY_VOICECOMMAND, KEY_PREVIOUSSONG/PLAYPAUSE/NEXTSONG | passed through (in Moonlight Previous/Next are Shift+Tab/Tab) |

The remote has no mute button.

## Volume

Aspect `volume` (`modules/kiosk/volume/`). Sway owns the volume keys (`XF86AudioRaiseVolume`, `XF86AudioLowerVolume`, `XF86AudioMute`), so apps never change their own volume as well.

| Option | Default | Meaning |
| --- | --- | --- |
| `tv.volume.mode` | `"local"` (usually `"cec"` on a Raspberry Pi) | `"local"`: the keys run `wpctl` (PipeWire, 5 % steps, at most 100 %). `"cec"`: the keys go to the TV or the audio system over HDMI-CEC |
| `tv.volume.cec.target` | `"auto"` | `"auto"`: the audio system (logical address 5) when it answers a poll, else the TV (0); `"audio"` or `"tv"` for one of them only |
| `tv.volume.cec.fallback` | `true` | when CEC does not work, use the local PipeWire volume (logged once); `false`: the keys do nothing |
| `tv.volume.cec.device` | `null` | the CEC adapter; `null` picks the first `/dev/cec*` with a valid physical address (on the Pi 5 the HDMI port a display is plugged into; `0.0.0.0` and `f.f.f.f` are skipped) |

How CEC mode works: the user unit `tv-volume` (`pkgs/tv-volume.sh`, bash + `cec-ctl` from v4l-utils) configures the adapter as a Playback device (`cec-ctl --playback`, OSD name "NixOS TV"; only if it has no logical address yet), polls the target and listens on a FIFO (`/run/user/1000/tv-volume.fifo`). Sway sends it `press <key>` on key down and on its own key repeat, and `release <key>` on key up (`bindsym --release`), through `dd oflag=nonblock` so sway never blocks on a dead daemon. A press sends `<User Control Pressed>` (volume-up 0x41, volume-down 0x42, mute 0x43), repeated every 300 ms while the key is held (CEC wants repeats within 450 ms), and the key up sends `<User Control Released>`. Mute is not repeated. Sway's repeats only keep the hold alive: a hold also ends 1 s after the last one, so a lost key up (sway drops a release binding when another key is pressed meanwhile) costs at most a second, not a runaway volume. Sway runs each binding as its own process, so a repeat can arrive just after the key up; a press of the same key within 200 ms of its release is ignored.

Why sway and not evdev: sway already receives the keys from keyd's virtual keyboard and must consume them anyway (otherwise mpv or Chromium change their own volume too), it gives press, repeat and release in any app and with the on-screen keyboard's grab, and the daemon needs no device discovery or `input` access. The timing (CEC repeat interval) lives in the daemon, which talks to the kernel's CEC framework only through `cec-ctl`.

Fallback: no adapter with a valid physical address, no logical address, no ACK for the poll (TV off, nothing connected), a failed transmit, or a `<Feature Abort>` for `<User Control Pressed>` switch to `wpctl` and log the reason once (`journalctl --user -u tv-volume`). Except after a Feature Abort, the daemon probes again every 60 s (and on a key press after that), so a TV switched on later is picked up. `/dev/cec*` belongs to the group `video` (udev rule), which the user `tv` is in.

To see a Feature Abort without root (`cec-ctl --monitor` needs `CAP_NET_ADMIN`), the daemon keeps `cec-ctl --wait-for-msgs` running, which makes it a CEC follower: the kernel still answers the core requests itself (physical address, OSD name, vendor ID, CEC version), but no longer Feature-Aborts the other ones, so `<Give Device Power Status>` is answered by `tv-power` (see Power; by this daemon with "on" when `tv.power.cec.enable` is off).

The TV's own remote: see Power.

Checking it on the Pi:

```
cec-ctl -d /dev/cec0 -x; cec-ctl -d /dev/cec1 -x   # physical address; the connected port is not f.f.f.f
cec-ctl -s -d /dev/cec0 -L                           # our logical address (4, 8 or 11 for playback; 15 = none)
cec-ctl -s -d /dev/cec0 --show-topology              # TV, audio system, other sources
cec-ctl -s -d /dev/cec0 -t 5 --poll                  # "Tx, Not Acknowledged" = no audio system
cec-ctl -s -d /dev/cec0 -t 5 --user-control-pressed ui-cmd=volume-up; cec-ctl -s -d /dev/cec0 -t 5 --user-control-released
journalctl --user -u tv-volume                       # which route was chosen and why
```

TV compatibility: many TVs (LG, Samsung, Sony) ignore volume keys from a playback device unless an audio system (soundbar/AVR, often over ARC) is present; some acknowledge them and do nothing, which cannot be detected (no Feature Abort), so set `tv.volume.mode = "local"` for such a TV. The TV's CEC function must be on (Anynet+, SimpLink, Bravia Sync, …). Some TVs switch input when a new device claims a logical address; the daemon claims it only once.

`nix build .#checks.x86_64-linux.volume` emulates the HDMI link with the kernel's `vivid` test driver (not in the NixOS kernel, built out of tree by `pkgs/vivid.nix`): its HDMI output is the TV box (`/dev/cec1`), its HDMI input plays TV and audio system (`--tv --audio`, logical addresses 0 and 5, `/dev/cec0`) and monitors the bus (vivid turns the keys it receives into an input device, which the test hides from libinput so they do not loop back into sway). It presses the remote's keys (uinput) and checks: the box reports its power status, a tap gives one press and one release to the audio system, a 2 s hold repeats the press until the key is released and then stops, mute, a Feature Abort switches to `wpctl`, without an audio system the TV gets the keys, no answer on the bus and a disconnected adapter fall back to `wpctl` (the volume changes).

## Power

Aspect `power` (`modules/kiosk/power.nix`, daemon `pkgs/tv-power.sh`, user unit `tv-power`). Standby, wake, restart and shut down, from the remote's power key, the launcher's power menu and the TV itself.

| Option | Default | Meaning |
| --- | --- | --- |
| `tv.power.enable` | `true` | the power key, the power menu and the daemon |
| `tv.power.cec.enable` | `tv.volume.mode == "cec"` | switch the TV with the box over HDMI-CEC; off (the VM): standby only powers the outputs off |
| `tv.power.cec.device` | `tv.volume.cec.device` | the CEC adapter (`null`: the first with a valid physical address) |
| `tv.power.standbyOnTvOff` | `true` | a `<Standby>` from the TV (its own remote switched it off) puts the box to standby |
| `tv.power.wakeOnTvOn` | `true` | the TV routing to the box's input (`<Set Stream Path>`, `<Routing Change>`, `<Routing Information>` to its physical address) wakes it |
| `tv.power.tvOffOnShutdown` | `true` | Restart and Shut down send the TV to standby first |
| `tv.power.idleStandby` | `null` | minutes without input until standby (`swayidle`, user unit `tv-idle`, see Settings page); a playing video inhibits idle (mpv, Chromium, Moonlight); `null`: never. The settings page can choose another value at run time |
| `tv.power.standbyGovernor` | `"powersave"` | CPU governor in standby (root unit `tv-standby-cpu`; the previous governor, `performance` on the Pi 3, comes back on wake); `null`: leave it |
| `tv.power.suspendAfter` | `null` | minutes in standby until the box suspends to RAM (`0`: right away); a key of the remote wakes it and the TV comes on; `null`: never (see Suspend) |
| `tv.power.longPress` | `800` | ms the power key is held for the power menu |
| `tv.cec.osdName` | `"NixOS TV"` | the name the TV shows for the box (at most 14 characters) |
| `tv.cec.remote.enable` | `tv.power.cec.enable` | the TV's own remote as input (below) |

Standby (power key tap, the menu's Standby, idle, or the TV going off): the launcher comes back (`tv-home`: the app on screen is frozen like on Home, so playback pauses), sway switches to the binding mode `tv-standby`, the outputs power off (`output * power off`), the TV gets `<Standby>`, the governor unit starts, and the box reports "standby" to `<Give Device Power Status>`. In `tv-standby` every remote key (OK, arrows, Back, Home, volume, media, power) is bound to `tv-power wake`, so the key that wakes does nothing else (sway does not pass on the release of a bound key either). Wake: governor back, outputs on, mode `default`, and over CEC `<Image View On>` (turns the TV on) and `<Active Source>` (switches it to the box). A wake caused by the TV itself skips `<Image View On>`. Holding the power key opens the power menu (from standby too: it wakes first).

Power menu: a power button next to the clock (Up from the tiles, OK opens it; Down goes back), or the power key held. Standby, Restart, Shut down, Cancel, in the style of the tile menu; Restart and Shut down ask for a second OK ("Really restart?"). The shell sends `{"type":"power","action":…}` to `tv-launcherd`, which runs `tv-power <action>`; `tv-home --power` (socket request `power_menu`) is Home with the menu open. Restart and Shut down are `systemctl reboot` / `poweroff` run by the user `tv`: a polkit rule allows exactly the logind reboot and power-off actions (incl. multiple sessions and inhibitors) and starting/stopping `tv-standby-cpu.service` for that user, nothing else. `tv-power standby|wake|toggle|menu|restart|shutdown` does the same from a shell (one line on `/run/user/1000/tv-power.fifo`); without the daemon Restart and Shut down still run.

CEC: `tv-power` uses the same adapter as `tv-volume` (`pkgs/tv-cec.sh`, which also serializes claiming the logical address so it happens once) and follows the bus with `cec-ctl --wait-for-msgs`. It claims `<Active Source>` when it starts, on wake and when the TV routes to the box again (e.g. after the TV's own input switching), answers `<Request Active Source>` while it has the input, `<Give Device Power Status>` with its real state and `<Menu Request>` with "activated". The kernel answers `<Give OSD Name>`, `<Give Physical Address>` and `<Get CEC Version>` itself. A new physical address (the box on another HDMI input, reported by the kernel, or set by `tv-cec-address` for a Pulse-Eight) is followed at once: routing to the new address wakes the box, routing to the old one does not.

### Suspend

With `tv.power.suspendAfter` the box suspends to RAM after that many minutes in standby (`systemctl suspend` by the user `tv`, which the polkit rule then allows as well). When the system resumes, `tv-resume.service` (ordered after `suspend.target`, only after a suspend that succeeded) runs `tv-power resumed`: the box wakes, outputs on, and over CEC the TV comes on and switches to the box. The remote is the wake-up source: a udev rule enables USB wakeup for `tv.remote.ids` (`tv-diag` shows it); the PC's firmware must allow wake from USB too (often "USB wake" or "Wake on USB" in the BIOS, and the remote's dongle on a port that stays powered in S3). While suspended the box does not see the bus: the TV switching to its input or asking for its power state goes unanswered, and `tv.power.wakeOnTvOn` cannot work. Meant for PCs (the Pi has no suspend to RAM). `checks.x86_64-linux.suspend` checks the wakeup rule (QEMU's USB tablet as the remote), that `tv-power resumed` wakes the box from standby, and that the box suspends a minute into standby and the VM reaches S3 (a VM without virtiofs, which cannot suspend). The resume itself is not covered: QEMU's USB controllers hang on S3 resume, and without them the test driver loses the guest. Not verified on a real PC: the resume, and whether the remote wakes it (that depends on the board).

### The TV's remote

With `tv.cec.remote.enable`, `<User Control Pressed>`/`<User Control Released>` from the TV become the USB remote's keys: Select → Enter, arrows, Back (0x0d, "Exit" in CEC 1.4) → Back (so tap: Escape, hold: Home, through keyd), Root Menu → Home, Setup/Contents Menu → Menu, digits → 0–9, Play/Pause → play-pause, Stop, Rewind, Fast forward, Forward/Backward → next/previous, Power → power. `tv-cec-keys` (Rust, `tv-shell/src/cec_keys.rs`) types them on a uinput keyboard with the remote's id (`tv.remote.ids`), so keyd maps them exactly like the remote's own; a TV repeats the press while a button is held, and a press without a repeat or release goes up after 550 ms. The kernel's own CEC key device is hidden from libinput (it sends KEY_OK for Select, which has no keysym in sway, so OK never worked that way). The user `tv` is in the group `uinput`.

What the TV needs: HDMI-CEC on (Samsung Anynet+, LG SimpLink, Sony Bravia Sync, Philips EasyLink, Panasonic VIERA Link, Toshiba CE-Link); on some TVs also "device control" / "remote control pass-through" for the input (Sony: "Device control" in Bravia Sync settings; Philips: "EasyLink remote control"). A TV sends its remote's keys only to the active source, which the box claims at start and on wake; some ask with `<Menu Request>` first, which the box answers. Keys the TV keeps for itself (volume, often Home and the color keys) never arrive.

Checking it on the Pi: `journalctl --user -u tv-power` (standby, wake, why, CEC errors), `cec-ctl -s -d /dev/cec0 -W` shows what the TV sends (stop `tv-power` first only if needed; several followers are fine).

`nix build .#checks.x86_64-linux.power` uses vivid as in the volume check (a TV on its HDMI input, a log of everything the TV receives) and checks: the box claims the input at start; the power key sends the screen to sleep (sway output power off, mode `tv-standby`), freezes the app, sends `<Standby>` to the TV and reports standby; OK wakes (`<Image View On>`, `<Active Source>`) without launching anything; a `<Standby>` broadcast from the TV puts the box to standby without sending one back and `<Set Stream Path>` to the box wakes it without `<Image View On>`; `<Menu Request>` and `<Request Active Source>` are answered; the TV's Right and Select open the second app and a held Back goes home; holding the power key opens the power menu and Standby works from it; Restart and Shut down from the launcher's menu, each confirmed with a second OK, send the TV to standby and reboot or power off the VM (checked in the journal of the previous boot).

## Launcher

The home screen is a Quickshell window (app_id `tv.launcher`, user unit `tv-launcher`, QML in `tv-shell/qml/`) fed by the daemon `tv-launcherd` (user unit `tv-launcherd`, Rust in `tv-shell/src/`) over a JSON-lines socket (`$XDG_RUNTIME_DIR/tv-launcherd.sock`). It leaves the screen to the wallpaper: the clock top right and one compact row of 16:9 tiles at the bottom left (the focused one enlarged, ringed and glowing in its colour, the others dimmed) with the focused app's name under its tile; Left/Right move, OK opens. The apps that can be installed are `tv.apps.<id> = { name; command; ... }` (nixos-tv defines youtube, moonfin, moonlight, zdf, phone and cast there); the ones on the launcher are listed in `tv.launcher.apps`, in tile order, like `environment.systemPackages`: `tv.launcher.apps = with config.tv.apps; [youtube moonfin cast];` (ids as strings work too; lists from several modules are concatenated; empty by default, so a host gets no apps until it lists them). Each app takes optional presentation fields: `description` (kept in the config, not shown on the home screen), `color` (`#rrggbb` brand color for the card and the backdrop) and `icon` (a PNG, drawn centered on the card). Missing fields fall back to a neutral color and the name's first letter. What a built-in app runs in the background exists only while it is listed (Cast: the DLNA renderer and its ports; Phone: the RTSP receiver and its port; Moonlight: the per-app remote keys). The YouTube, ZDF, Phone (Android) and Cast (DLNA) logos are Simple Icons SVGs (CC0, `pkgs/simple-icons.nix`) rendered to PNG at build time; Moonfin uses the icon its release ships. `nix build .#checks.x86_64-linux.launcher-look` boots the launcher with these apps and saves screenshots.

OK asks the daemon to launch the app when it is let go (`tv-launch <id>` does the same from a shell; Home runs `tv-home`, which asks the daemon to bring the launcher back, or does it itself through sway when the daemon does not answer). Each app runs as its own transient user unit `tv-app-<id>` (described as `tv-app:<id>`). Launches are serialized with a lock in `$XDG_RUNTIME_DIR`; an unknown id is an error and leaves the running apps alone. Apps stay alive in the background (`tv.launcher.background`, on by default): Home, or opening another app, takes the app on screen off it and freezes its processes (the cgroup freezer on the unit's delegated `app` subgroup, so systemd's own `ExecStop`/`ExecStopPost` never run frozen and an app killed while frozen still ends cleanly; `ExecStop` is `tv-home --thaw`, and the daemon thaws before every stop, so apps get SIGTERM and save; no CPU at all while frozen; media pauses and goes on where it was once thawed, so YouTube keeps playing), and opening it again thaws it and shows its window at once, without a start. An app with `tv.apps.<id>.background = false`, any app with `background.enable = false`, and an app that has no window yet stop instead; with `background.freeze = false` background apps keep running unfrozen. At most `background.max` (default 3) apps run at once: a cold start first stops the least recently opened ones (a normal stop, so apps save on SIGTERM). A tile whose app is alive has a small dot under it. Holding OK on a tile (`theme.motion.longPress`, 600 ms; the shell times the press from key down to key up and ignores the key repeats) opens a small menu above it instead: Open, and for an app alive in the background Close (the same stop as an eviction: thawed first, then SIGTERM, so an app can save its state; the dot goes) and Restart (Close, then a fresh start); Up/Down move, OK chooses, Back closes the menu. `tv-launch --close <id>` and `tv-launch --restart <id>` do the same from a shell (socket requests `close` and `restart`, answered with `closed` and `launched`). When an app's unit ends by itself (the app quit or crashed), its `ExecStopPost` (`tv-home --gone <id>`) tells the daemon, which forgets it, brings the launcher back if that app was on screen, and starts it afresh next time. An app that is still starting is left alone when opened again. From the moment a start is decided until the app's window is on screen, the launcher marks the tile as starting: the tile pulses with a spinner and the name under it reads "Starting <name>…". Pressing OK on that tile again is ignored. Sway keeps the launcher on the workspace `home` and maps every new app window on the workspace `apps`, which lives on a virtual output (`HEADLESS-1`, created at session start, its name in `TV_LAUNCHERD_BACKSTAGE`) where the app renders as usual but out of sight, so an app coming up (an empty first frame, leaving and re-entering fullscreen, a resize; Moonfin does all three) is never on screen. The `assign` rule matches every window by its shell (`[shell=".*"]`), not by its app id, so a window that maps before it has an app id goes backstage too; and the daemon follows sway's window events and moves any window other than the launcher off the launcher's workspace to the backstage, so the launcher never shares the screen with an app tiled next to it. An app unit's late `gone` (from its `ExecStopPost`) is ignored once a new unit of that app runs, and each start is tracked on its own, so a Restart, or Close and then OK, shows the new window like any start. The daemon moves the window to the app's own workspace `app-<id>` on the screen once it is fullscreen and has kept its place for 0.3 s while the virtual output shows more than black (a tiny `grim` grab), or for 1.5 s whatever it shows, or 8 s after it appeared at the latest. The mark goes away when the app is on screen, or when its unit stops (Home, or the app failed). `nix build .#checks.x86_64-linux.launch` records the screen and the window events while Moonfin and a dummy app start and come back from the background, and fails on a black frame, a launcher that leaves fullscreen, an app shown before it is fullscreen, a slow return from the background or a wrong eviction. A failed launch is shown for a few seconds at the top of the screen, and so is OK while the shell has lost the daemon. The clock is formatted by the daemon (chrono strftime, so `%-d` and `%V` work) and sent each minute.

## Launcher settings

Everything the launcher shows is set in the NixOS configuration and rendered to `/etc/tv/launcher.json` (`version`, the sorted `apps`, `tv.launcher.{clock,wallpaper,theme,layout}`; the NixOS options are the only place defaults live; if the file is missing or invalid, the daemon logs why and keeps the last good config). The daemon polls it (it follows the `/etc/static` symlinks, so a switch to a new generation counts as a change) every 2 seconds and sends the new tiles and look to the shell, without restarting either. `tv.launcher.theme` (font, colours, opacities, text sizes, radii, focus scale and ring, animation times) and `tv.launcher.layout` (clock corner, insets, tile, label and logo size, in pixels of a 1080p screen) set the whole look; their defaults are in `modules/kiosk/launcher/{theme,layout}.nix` and nowhere else. The QML tree is linked at `/etc/tv/launcher-shell`; when a switch changes it, the daemon tells the shell, which reloads its QML in place. Sway runs from `/etc/tv/sway.conf`, and the activation script `tv-sway-reload` runs `swaymsg reload` when sway is running, so `nixos-rebuild switch` (or a deploy) applies sway changes too; if sway is not running, the script does nothing. keyd restarts on its own when `/etc/keyd/*.conf` changes (`restartTriggers` in the nixpkgs keyd module).

```nix
tv.launcher = {
    clock = {
        enable = true;
        format = "%H:%M";
        dateFormat = "%A, %-d %B";
    };
    wallpaper = {
        enable = true;
        sources = [
            {
                type = "wikimedia";
                kind = "category";
                categories = ["Featured pictures of landscapes" "Featured pictures of mountains" "Featured pictures of lakes"];
                limit = 50;
                minWidth = 1920;
                minAspect = 1.45;
                exclude = ["painting" "map" "castle" "train"];
            }
        ];
        mode = "random";
        interval = "10min";
        attribution = true;
        cache.size = 200;
        userAgent = "nixos-tv-launcher/0.2.0 (personal TV launcher)";
    };
};
```

| Option | Default | Meaning |
| --- | --- | --- |
| `clock.enable` | `true` | show the clock |
| `clock.format`, `clock.dateFormat` | `"%H:%M"`, `"%A, %-d %B"` | strftime formats (chrono: `%-d`, `%V` and friends); an empty `dateFormat` hides the date line |
| `wallpaper.enable` | `true` | `false` keeps the plain backdrop tinted with the focused app's color |
| `wallpaper.sources` | one Wikimedia source of nature photography | a list of typed sources, mixed into one rotation (see below) |
| `wallpaper.mode` | `"random"` | `"random"` (never the same image twice in a row), `"sequential"` (album order over all sources, wraps), `"daily"` (one image per calendar day) |
| `wallpaper.interval` | `"10min"` | how often to change: a number with `s`, `min`, `h` or `d`, at most a year |
| `wallpaper.attribution` | `true` | the line bottom left: title · author · licence. Wikimedia images are mostly CC BY-SA, which requires it |
| `wallpaper.cache.size` | `200` | MB kept in `~/.cache/tv-launcher/wallpapers` (least recently used images are removed first) |
| `wallpaper.userAgent` | `"nixos-tv-launcher/<version> (personal TV launcher)"` | sent with every request, as the [Wikimedia User-Agent policy](https://foundation.wikimedia.org/wiki/Policy:Wikimedia_Foundation_User-Agent_Policy) asks. Add a project URL if you like; it is world-readable in the Nix store, so do not put an email address you want to keep private in it |

Sources (each entry an attribute set with its `type`; an unknown type fails at build time, and the old single-source options `source`, `wikimedia.*`, `local.path` and `cacheSize` fail with a hint to `sources`):

| `type` | Fields | Meaning |
| --- | --- | --- |
| `"wikimedia"` | `kind = "category"` (default) or `"potd"`; `categories` (with or without `Category:`; default: the Commons featured pictures of landscapes, mountains, lakes, waterfalls, forests, coasts, beaches, aurora and the Milky Way); `limit` (files per category, default 50); `days` (1–50, default 30); `minWidth` (default 1920 px); `minAspect` (width over height, default 1.45); `exclude` (words, default painting, drawing, map, castle, church, train and the like) | `category`: the newest `limit` files of each category, taken in turn so the categories mix; `potd`: the Commons Picture of the Day for today and the `days - 1` days before. Either way only files that make a wallpaper are kept: JPEG, PNG or WebP (no SVG, TIFF or GIF), at least `minWidth` wide and `minAspect` times as wide as high, and no `exclude` word (or that word with an `s`) in the file name or its categories; `minWidth = 0; minAspect = 0; exclude = [];` keeps everything |
| `"local"` | `path` | a directory of `.jpg`, `.jpeg`, `.png` or `.webp` images, shown in file name order. An optional `<image>.json` next to an image sets `title`, `author` and `licence`; otherwise the title is the file name |

Mountains alone: `{ type = "wikimedia"; categories = ["Featured pictures of mountains"]; }`. Today's Picture of the Day alone, whatever it shows: `{ type = "wikimedia"; kind = "potd"; days = 1; minWidth = 0; minAspect = 0; exclude = []; }`. A month of them plus your own album: `sources = [ { type = "wikimedia"; kind = "potd"; } { type = "local"; path = ./pictures; } ];` with `mode = "sequential";`.

### Wallpaper

The image fills the screen behind everything, decoded at screen size and scaled to cover it; a dark gradient at the top and the bottom (`tv.launcher.theme.scrim`) keeps the clock, the tiles and the attribution readable, and the focused app's color stays as a faint glow. Images change with a 1.5 s cross-fade.

How Wikimedia images are fetched: the Commons API (`https://commons.wikimedia.org/w/api.php`). Each category is listed with one request, `generator=categorymembers` (newest first) plus `prop=imageinfo&iiprop=url|size|mime|extmetadata&iiurlwidth=<width>`, which returns a thumbnail URL, the size and type, and the title, author, licence and categories, so the filters need no further request; a category that fails is left out of that listing (the source fails only when all do), and a busy answer (429, 503) is retried twice as `Retry-After` says. The default categories (`modules/kiosk/launcher/_nature.nix`) were checked against the API in December 2026: of their newest 50 files each, about 270 of 380 pass the default filters. Wikimedia only serves standard thumbnail widths and rounds any other request up (in December 2026: 1280, 1920 and 3840 px; 2560 is served as 3840), so the daemon asks for the largest of 960, 1280, 1920 and 3840 that is not wider than the screen (the shell reports its size in device pixels): 1920 px on a 1080p or 1440p screen, 3840 px on a 4K one. The Picture of the Day comes from the `Template:Potd/YYYY-MM-DD` pages (`prop=images`, one request for up to 50 days) followed by one `imageinfo` request. Each source is listed at most once an hour; only the image about to be shown is downloaded (with curl: HTTPS only, also after at most 5 redirects, bounded in time and size; non-https thumbnail URLs are ignored).

The rotation runs on its own thread in `tv-launcherd`, so neither the daemon's socket nor the shell ever waits for the network. Failures are only logged (`journalctl --user -u tv-launcherd`). Offline, a source keeps the pictures it listed last; when nothing can be fetched the daemon shows images from the cache; with an empty cache it keeps the current image, or the plain backdrop. It never goes black and never crashes because of a wallpaper.

Sources are modules in `tv-shell/src/wallpaper/sources/`: a type implementing `Source` (`list` and `fetch`), a variant of `SourceSpec` (its typed options) and a line in `source::create`, plus a submodule in `modules/kiosk/launcher/wallpaper.nix`. Immich (an album through its API) is the planned next type: `{ type = "immich"; url; album; apiKeyFile; }`, with the API key read from a file at run time, never from the Nix store. Google Photos is harder: since March 2025 the Library API only returns media the app itself uploaded, so a user's own albums can only be reached through the Picker API, which needs an interactive selection on a phone or computer.

### Idle cost

Measured by `nix build .#checks.x86_64-linux.idle` (tv-vm apps, local wallpaper source, 2560x1440 VM with the software Qt renderer and pixman sway, so the shell's numbers are an upper bound for a GPU): after 60 s on the launcher, the two units are sampled from `/proc` over 60 s. Wakeups are context switches per second, summed over the threads alive at each sample (a thread that comes and goes within the window is missed; the check reports `threads_changed` and warns when the set differs). The check fails above 1 % CPU for the daemon or 5 % for the shell.

| Date | Unit | CPU | Wakeups/s | RSS | Threads |
| --- | --- | --- | --- | --- | --- |
| 2026-12-09 | tv-launcherd | 0.00 % | 1.5 | 3.1 MiB | 6 |
| 2026-12-09 | tv-launcher (qs) | 0.03 % | 8.5 | 152.5 MiB | 8 |

### Option reference

Every launcher and keyboard option with its type and default, generated from the declarations (`nix run .#options-doc` rewrites this table; `checks.options-doc` fails when it is out of date). `<name>` is an app id; `sources.*.<wikimedia>` and `sources.*.<local>` are the fields of a source entry with `type = "wikimedia"` or `type = "local"`. Sizes are pixels of a 1080p screen (scaled to the real one), opacities 0 to 1, motion values milliseconds.

<!-- options:begin -->
| Option | Type | Default |
| --- | --- | --- |
| `tv.apps` | (attribute set of (submodule)) or (list of anything) convertible to it | `{ }` |
| `tv.apps.<name>.background` | boolean | `true` |
| `tv.apps.<name>.color` | null or string matching the pattern #[0-9a-fA-F]{6} | `null` |
| `tv.apps.<name>.command` | string | (required) |
| `tv.apps.<name>.description` | string | `""` |
| `tv.apps.<name>.icon` | null or absolute path | `null` |
| `tv.apps.<name>.name` | string | (required) |
| `tv.keyboard.backspaceIsBack` | list of string | `[ ]` |
| `tv.keyboard.chromiumFlags` | list of string | `lib.optionals config.tv.keyboard.enable [ "--enable-wayland-ime" "--wayland-text-input-version=3" ]` |
| `tv.keyboard.enable` | boolean | `true` |
| `tv.keyboard.hidePreview` | list of string | `[ ]` |
| `tv.keyboard.layout` | string matching the pattern [a-z]+ | `"us"` |
| `tv.keyboard.optOut` | string | `"QT_IM_MODULE=compose GTK_IM_MODULE=gtk-im-context-simple"` |
| `tv.keyboard.package` | package | `pkgs.callPackage ./pkgs/tv-keyboard.nix { }` |
| `tv.keyboard.phone.allowFrom` | list of string | `[ "10.0.0.0/8" "172.16.0.0/12" "192.168.0.0/16" "fc00::/7" "fe80::/10" ]` |
| `tv.keyboard.phone.enable` | boolean | `true` |
| `tv.keyboard.phone.host` | null or string | `null` |
| `tv.keyboard.phone.linger` | positive integer, meaning >0 | `120` |
| `tv.keyboard.phone.port` | 16 bit unsigned integer; between 0 and 65535 (both inclusive) | `8765` |
| `tv.keyboard.shell` | absolute path | `config.tv.keyboard.package.shell` |
| `tv.keyboard.size.action` | positive integer, meaning >0 | `22` |
| `tv.keyboard.size.bottom` | positive integer, meaning >0 | `44` |
| `tv.keyboard.size.fade` | positive integer, meaning >0 | `140` |
| `tv.keyboard.size.gap` | positive integer, meaning >0 | `12` |
| `tv.keyboard.size.glyph` | positive integer, meaning >0 | `30` |
| `tv.keyboard.size.key` | positive integer, meaning >0 | `64` |
| `tv.keyboard.size.label` | positive integer, meaning >0 | `30` |
| `tv.keyboard.size.preview` | positive integer, meaning >0 | `60` |
| `tv.keyboard.size.previewGap` | positive integer, meaning >0 | `24` |
| `tv.keyboard.size.previewText` | positive integer, meaning >0 | `30` |
| `tv.keyboard.size.radius` | positive integer, meaning >0 | `16` |
| `tv.keyboard.size.top` | positive integer, meaning >0 | `28` |
| `tv.keyboard.size.unit` | positive integer, meaning >0 | `92` |
| `tv.keyboard.variant` | string matching the pattern [a-z0-9_]* | `""` |
| `tv.launcher.apps` | list of (an entry of tv.apps or its id) | `[ ]` |
| `tv.launcher.background.enable` | boolean | `true` |
| `tv.launcher.background.freeze` | boolean | `true` |
| `tv.launcher.background.max` | positive integer, meaning >0 | `3` |
| `tv.launcher.clock.dateFormat` | string | `"%A, %-d %B"` |
| `tv.launcher.clock.enable` | boolean | `true` |
| `tv.launcher.clock.format` | string | `"%H:%M"` |
| `tv.launcher.layout.attribution.bottom` | unsigned integer, meaning >=0 | `36` |
| `tv.launcher.layout.bottom` | unsigned integer, meaning >=0 | `100` |
| `tv.launcher.layout.card.height` | unsigned integer, meaning >=0 | `144` |
| `tv.launcher.layout.card.marker` | unsigned integer, meaning >=0 | `5` |
| `tv.launcher.layout.card.spacing` | unsigned integer, meaning >=0 | `32` |
| `tv.launcher.layout.card.spinnerMargin` | unsigned integer, meaning >=0 | `14` |
| `tv.launcher.layout.card.width` | unsigned integer, meaning >=0 | `256` |
| `tv.launcher.layout.clock.gap` | unsigned integer, meaning >=0 | `2` |
| `tv.launcher.layout.clock.position` | one of "top-right", "top-left" | `"top-right"` |
| `tv.launcher.layout.inset` | unsigned integer, meaning >=0 | `96` |
| `tv.launcher.layout.label.gap` | unsigned integer, meaning >=0 | `22` |
| `tv.launcher.layout.logo.height` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.56` |
| `tv.launcher.layout.logo.width` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.62` |
| `tv.launcher.layout.menu.gap` | unsigned integer, meaning >=0 | `24` |
| `tv.launcher.layout.menu.indent` | unsigned integer, meaning >=0 | `20` |
| `tv.launcher.layout.menu.padding` | unsigned integer, meaning >=0 | `8` |
| `tv.launcher.layout.menu.row` | unsigned integer, meaning >=0 | `56` |
| `tv.launcher.layout.menu.title` | unsigned integer, meaning >=0 | `40` |
| `tv.launcher.layout.menu.width` | unsigned integer, meaning >=0 | `300` |
| `tv.launcher.layout.toast.paddingX` | unsigned integer, meaning >=0 | `28` |
| `tv.launcher.layout.toast.paddingY` | unsigned integer, meaning >=0 | `14` |
| `tv.launcher.layout.top` | unsigned integer, meaning >=0 | `64` |
| `tv.launcher.lite` | boolean | `false` |
| `tv.launcher.package` | package | `pkgs.callPackage ./pkgs/tv-launcherd.nix { }` |
| `tv.launcher.shell` | absolute path | `config.tv.launcher.package.shell` |
| `tv.launcher.softwareRendering` | boolean | `false` |
| `tv.launcher.theme.colors.accent` | string matching the pattern #[0-9a-fA-F]{6} | `"#3d4a63"` |
| `tv.launcher.theme.colors.backdrop` | string matching the pattern #[0-9a-fA-F]{6} | `"#171c28"` |
| `tv.launcher.theme.colors.background` | string matching the pattern #[0-9a-fA-F]{6} | `"#07080c"` |
| `tv.launcher.theme.colors.ring` | string matching the pattern #[0-9a-fA-F]{6} | `"#ffffff"` |
| `tv.launcher.theme.colors.shadow` | string matching the pattern #[0-9a-fA-F]{6} | `"#000000"` |
| `tv.launcher.theme.colors.text` | string matching the pattern #[0-9a-fA-F]{6} | `"#ffffff"` |
| `tv.launcher.theme.effects.glow` | boolean | `true` |
| `tv.launcher.theme.effects.shadows` | boolean | `true` |
| `tv.launcher.theme.effects.smoothShapes` | boolean | `true` |
| `tv.launcher.theme.focus.ring` | positive integer, meaning >0 | `4` |
| `tv.launcher.theme.focus.scale` | integer or floating point number between 1.0 and 1.5 (both inclusive) | `1.1` |
| `tv.launcher.theme.font` | string | `"Inter"` |
| `tv.launcher.theme.glow.x` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.74` |
| `tv.launcher.theme.glow.y` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.36` |
| `tv.launcher.theme.motion.backdrop` | unsigned integer, meaning >=0 | `400` |
| `tv.launcher.theme.motion.fade` | unsigned integer, meaning >=0 | `300` |
| `tv.launcher.theme.motion.focus` | unsigned integer, meaning >=0 | `160` |
| `tv.launcher.theme.motion.longPress` | unsigned integer, meaning >=0 | `600` |
| `tv.launcher.theme.motion.pulse` | unsigned integer, meaning >=0 | `700` |
| `tv.launcher.theme.motion.spinner` | unsigned integer, meaning >=0 | `2000` |
| `tv.launcher.theme.motion.toast` | unsigned integer, meaning >=0 | `5000` |
| `tv.launcher.theme.motion.wallpaper` | unsigned integer, meaning >=0 | `1500` |
| `tv.launcher.theme.opacity.attribution` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.72` |
| `tv.launcher.theme.opacity.date` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.8` |
| `tv.launcher.theme.opacity.dimmed` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.72` |
| `tv.launcher.theme.opacity.glow` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.75` |
| `tv.launcher.theme.opacity.label` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.85` |
| `tv.launcher.theme.opacity.marker` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.8` |
| `tv.launcher.theme.opacity.menu` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.88` |
| `tv.launcher.theme.opacity.menuBorder` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.16` |
| `tv.launcher.theme.opacity.pulse` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.55` |
| `tv.launcher.theme.opacity.ring` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.95` |
| `tv.launcher.theme.opacity.tint` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.3` |
| `tv.launcher.theme.opacity.toast` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.85` |
| `tv.launcher.theme.opacity.toastBorder` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.2` |
| `tv.launcher.theme.opacity.wallpaperGlow` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.1` |
| `tv.launcher.theme.radius.card` | positive integer, meaning >0 | `22` |
| `tv.launcher.theme.radius.menu` | positive integer, meaning >0 | `20` |
| `tv.launcher.theme.scrim.bottom` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.88` |
| `tv.launcher.theme.scrim.bottomReach` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.45` |
| `tv.launcher.theme.scrim.top` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.45` |
| `tv.launcher.theme.scrim.topReach` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.2` |
| `tv.launcher.theme.shadow.card.blur` | positive integer, meaning >0 | `24` |
| `tv.launcher.theme.shadow.card.offset` | unsigned integer, meaning >=0 | `10` |
| `tv.launcher.theme.shadow.card.opacity` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.45` |
| `tv.launcher.theme.shadow.glow.blur` | positive integer, meaning >0 | `36` |
| `tv.launcher.theme.shadow.glow.offset` | unsigned integer, meaning >=0 | `12` |
| `tv.launcher.theme.shadow.glow.opacity` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.55` |
| `tv.launcher.theme.shadow.text.offset` | unsigned integer, meaning >=0 | `2` |
| `tv.launcher.theme.shadow.text.opacity` | integer or floating point number between 0.0 and 1.0 (both inclusive) | `0.5` |
| `tv.launcher.theme.size.attribution` | positive integer, meaning >0 | `18` |
| `tv.launcher.theme.size.clock` | positive integer, meaning >0 | `56` |
| `tv.launcher.theme.size.date` | positive integer, meaning >0 | `24` |
| `tv.launcher.theme.size.label` | positive integer, meaning >0 | `24` |
| `tv.launcher.theme.size.marker` | positive integer, meaning >0 | `6` |
| `tv.launcher.theme.size.menu` | positive integer, meaning >0 | `26` |
| `tv.launcher.theme.size.menuTitle` | positive integer, meaning >0 | `18` |
| `tv.launcher.theme.size.monogram` | positive integer, meaning >0 | `64` |
| `tv.launcher.theme.size.spinner` | positive integer, meaning >0 | `40` |
| `tv.launcher.theme.size.toast` | positive integer, meaning >0 | `26` |
| `tv.launcher.wallpaper.attribution` | boolean | `true` |
| `tv.launcher.wallpaper.cache.size` | positive integer, meaning >0 | `200` |
| `tv.launcher.wallpaper.enable` | boolean | `true` |
| `tv.launcher.wallpaper.interval` | an interval up to a year: a number with s, min, h or d | `"10min"` |
| `tv.launcher.wallpaper.mode` | one of "random", "sequential", "daily" | `"random"` |
| `tv.launcher.wallpaper.sources` | list of (wallpaper source: an attribute set with type = "local" or "wikimedia") | `[ { type = "wikimedia"; } ]` |
| `tv.launcher.wallpaper.sources.*.<local>.path` | absolute path | (required) |
| `tv.launcher.wallpaper.sources.*.<local>.type` | value "local" (singular enum) | (required) |
| `tv.launcher.wallpaper.sources.*.<wikimedia>.categories` | list of string | `[ "Featured pictures of landscapes" "Featured pictures of mountains" "Featured pictures of lakes" "Featured pictures of waterfalls" "Featured pictures of forests" "Featured pictures of coasts" "Featured pictures of beaches" "Featured pictures of aurora" "Featured pictures of the Milky Way" ]` |
| `tv.launcher.wallpaper.sources.*.<wikimedia>.days` | integer between 1 and 50 (both inclusive) | `30` |
| `tv.launcher.wallpaper.sources.*.<wikimedia>.exclude` | list of string | `[ "painting" "drawing" "illustration" "engraving" "lithograph" "artwork" "poster" "map" "diagram" "sculpture" "statue" "telescope" "castle" "palace" "church" "chapel" "cathedral" "temple" "garden" "cityscape" "skyline" "train" "locomotive" "railway" ]` |
| `tv.launcher.wallpaper.sources.*.<wikimedia>.kind` | one of "category", "potd" | `"category"` |
| `tv.launcher.wallpaper.sources.*.<wikimedia>.limit` | positive integer, meaning >0 | `50` |
| `tv.launcher.wallpaper.sources.*.<wikimedia>.minAspect` | nonnegative integer or floating point number, meaning >=0 | `1.45` |
| `tv.launcher.wallpaper.sources.*.<wikimedia>.minWidth` | unsigned integer, meaning >=0 | `1920` |
| `tv.launcher.wallpaper.sources.*.<wikimedia>.type` | value "wikimedia" (singular enum) | (required) |
| `tv.launcher.wallpaper.userAgent` | single-line string | `"nixos-tv-launcher/${config.tv.launcher.package.version} (personal TV launcher)"` |
| `tv.screensaver.delay` | an interval up to a year: a number with s, min, h or d | `"10min"` |
| `tv.screensaver.enable` | boolean | `true` |
| `tv.screensaver.interval` | an interval up to a year: a number with s, min, h or d | `"30s"` |
| `tv.screensaver.pan` | boolean | `true` |
| `tv.settings.enable` | boolean | `true` |
| `tv.settings.sections` | list of (one of "wifi", "audio", "display", "standby", "screensaver", "about") | `lib.optional config.networking.networkmanager.enable "wifi" ++ [ "audio" "display" ] ++ lib.optional config.tv.power.enable "standby" ++ [ "screensaver" "about" ]` |
<!-- options:end -->

## Settings page

A gear next to the power button by the clock (Up from the tiles reaches the power button, Left the gear; with the clock top left it is Right) opens the settings page, full screen over the dimmed wallpaper (the home screen's tiles, clock and buttons fade out under it). Its home is a grid of big tiles, three to a row, one per section, each with an icon, its name and where it stands (the network and its signal, the sound output, the resolution, …); the focused tile is white and lifted like a launcher tile. The arrows move, OK opens a section, Back closes the page and leaves the focus on the gear.

A section has a big tile on the left with its state (CONNECTED and the network, NOW and the resolution, a small live preview for the screensaver) and its rows on the right, a hint at the bottom. Up/Down move (the focus starts on the one in use), OK does a row's action: a switch turns over, a single action runs (Restart… and Forget first ask on a card in the middle, Back or Cancel there does nothing), a row with several (Connect or Forget a saved network) asks on a card which one. A ‹ value › row (Standby, Screensaver start) changes with Left/Right in place and is saved when the keys rest. Back goes back to the home tiles, with that section's tile focused. Everything works with the remote's arrows, OK and Back.

| Section | Tile | Rows |
| --- | --- | --- |
| Wi-Fi | the network in use, its signal (in words and %) and address | every network in range (signal as an icon, Connected, Saved, Secured with a lock, or Open); OK: Connect, Forget (asks on a card); a new secured network asks for its password in a field of its own, typed with the on-screen keyboard (or from a phone through its QR code), Done connects; saved networks out of range (Forget); Search for networks |
| Sound | the output in use, its kind and where the volume keys go (`tv.volume.mode`: the TV over HDMI-CEC or this box) | every PipeWire sink with its kind (HDMI, Bluetooth, Analog), the one in use checked; OK makes it the default (`wpctl set-default`; WirePlumber remembers it) |
| Display | the mode in use, the screen and output | Back to the default (with a saved choice); with more than one screen connected, every screen (make and model, connector), the one showing checked: OK shows the picture there and asks "Keep …?" like a mode, so a screen nobody watches goes back after 15 s; every mode the output offers (distinct, largest first, refresh rate in Hz), the one in use checked; OK applies one at once and asks "Keep …?" on a card with a 15 s countdown: Keep saves it, Go back or Back or 15 s without an answer restore the previous one, so a mode the TV cannot show never leaves a black screen |
| Standby | when the TV goes to standby | Standby when idle ‹ Never, 15 min, 30 min, 1 h, 2 h (and the configured value) › |
| Screensaver | a preview: the wallpaper and the clock | on/off switch, Start after ‹ 1 to 30 min, only delays shorter than standby ›, Show it now |
| About | name and address | name, IPv4 addresses, NixOS version, generation (from `/nix/var/nix/profiles/system`), configuration revision (when `system.configurationRevision` is set), uptime, free storage and memory; Restart… and Shut down… (ask on a card first) |

How it works: the page is drawn by the shell (`tv-shell/qml/launcher/Settings.qml`, icons in `Icon.qml`), but every section is built by `tv-launcherd` (`tv-shell/src/settings/`) as its state (`status`: the tile's label, title, detail and the home tile's line), rows (label, value, what OK offers, and how to draw it: `kind` heading, toggle or stepper, an `icon`, a `trail` icon, `current`) and a `hint`, sent as a `settings` event; the shell asks with `{"type":"settings","section":…}` (every section when the page opens, for the home tiles) and answers with `{"type":"setting","section":…,"action":…,"value":…}`. The daemon does the work on a thread of its own and sends the section again to every shell, with a short notice (Connected to …) for a toast. It runs `nmcli`, `pw-dump`/`wpctl`, `ip` and sway IPC; nothing here needs root. The page keeps `tv.launcher.lite`'s look: no shadows and no animations there.

Wi-Fi: NetworkManager through `nmcli`. A polkit rule lets the user `tv` (only) scan, connect and disconnect, and add and delete system connections (`org.freedesktop.NetworkManager.{network-control,wifi.scan,settings.modify.system,settings.modify.own}`); nothing else is granted. A password goes from the shell to the daemon over the user's socket and from there to NetworkManager in a file in `$XDG_RUNTIME_DIR` (mode 0600, removed right after `nmcli connection up … passwd-file`), never on a command line or in a log; NetworkManager stores it in the new connection like any other (in `/etc/NetworkManager/system-connections`, root only). A connection that fails is deleted again. Profiles from the NixOS configuration (`networking.networkmanager.ensureProfiles`, e.g. the `wifi` profile of `nixosModules.wifi`) are listed and can be connected, but not forgotten: they would come back with the next boot or switch anyway, so OK on them only says "This network is set in the NixOS configuration". Only WPA/WPA2/WPA3 personal and open networks; enterprise (802.1X) networks need a profile in the configuration. The section is there when `networking.networkmanager.enable` is.

Runtime choices and the configuration: the NixOS options are the defaults; the page's choices are kept in `$XDG_STATE_HOME/tv/settings.json` (`/home/tv/.local/state/tv/settings.json`: `idleStandby` in minutes, 0 for never; `screensaver`; `screensaverDelay` in seconds; `displayMode`; `displayOutput`) and win over them, as follows:

- A choice counts only while its section is in `tv.settings.sections` (and `tv.settings.enable` is on); remove the section and the option alone decides again (the file is left alone).
- Choosing the configured value again removes the choice from the file, so a later change of the option takes effect.
- Wi-Fi networks and the audio sink live in NetworkManager and WirePlumber themselves, not in the file; declarative Wi-Fi profiles are never changed.
- The screen: `displayOutput` comes before `tv.display.output`; keeping the screen the configuration picks anyway saves nothing.
- `idleStandby` and the screensaver are read by `tv-settings idle` (user unit `tv-idle`, which runs `swayidle`) at its start; the daemon restarts the unit after a change and after a switch that changes the `settings` section of `/etc/tv/launcher.json`. The screen and the resolution are applied by `tv-settings display`, run by sway (`exec_always`) at its start and after every reload (also without the settings page, for `tv.display.output`) (which first brings back `tv.display.mode`); it notes the configured mode per output in `$XDG_RUNTIME_DIR/tv-display-default.json`, which Back to the default goes back to. A saved mode the output does not offer is left alone.
- To start over: delete the file (or the entry) and restart `tv-idle` or log in again.

| Option | Default | Meaning |
| --- | --- | --- |
| `tv.settings.enable` | `true` | the gear and the page |
| `tv.settings.sections` | `wifi` (with NetworkManager), `audio`, `display`, `standby` (with `tv.power`), `screensaver`, `about` | the sections, in this order |

## Screensaver

After `tv.screensaver.delay` without input, anywhere (the launcher or an app) but never while a video plays, a slideshow of the launcher's wallpapers covers the screen: each picture cross-fades into the next every `interval`, slowly zooming and drifting sideways (Ken Burns), under a large clock and date (the launcher's `tv.launcher.clock` formats) and the picture's attribution. Any key ends it and does nothing else; the power key still means standby, Home still goes home. It comes before idle standby: its delay must be shorter than `tv.power.idleStandby` (checked at build time; at run time a screensaver that would come after standby is skipped and the Screensaver section says so).

How it works: the same `swayidle` as idle standby (`tv-idle`), so the same idle inhibitors keep it away (mpv, Chromium and Moonlight inhibit idle while they play; a frozen or backstage app does not count, sway honours only visible inhibitors). Its timeout runs `tv-launch --screensaver on`, the first input after it `tv-launch --screensaver off` (socket request `screensaver`, broadcast as a `screensaver` event). The launcher's Quickshell process shows a layer-shell surface on the overlay layer with exclusive keyboard focus (namespace `tv-screensaver`), so it covers fullscreen apps and the key that ends it goes nowhere else; it is unmapped (and its images freed) when it ends, Home (`tv-home`, also on standby) ends it too. The pictures are the wallpaper rotation's: the local sources' files and every picture in the wallpaper cache (`~/.cache/tv-launcher/wallpapers`), at most 100, in random order; the screensaver never downloads. With no pictures (wallpapers off, empty cache) it shows the clock on black. Two pictures are decoded at a time, at screen size (12 % larger with pan).

| Option | Default | Meaning |
| --- | --- | --- |
| `tv.screensaver.enable` | `true` | the screensaver (the settings page may turn it off or on at run time) |
| `tv.screensaver.delay` | `"10min"` | time without input until it starts (a number with `s`, `min`, `h` or `d`) |
| `tv.screensaver.interval` | `"30s"` (`tv.launcher.lite`: `"2min"`) | how long each picture stays |
| `tv.screensaver.pan` | `true` (`tv.launcher.lite`: `false`) | slow zoom and drift; off, the pictures stand still (no full-screen transform every frame on a Pi 3) |

The cross-fade takes twice `tv.launcher.theme.motion.wallpaper` (3 s; with `lite` it is 0, so pictures switch at once).

`nix build .#checks.x86_64-linux.settings` boots a kiosk with two simulated Wi-Fi radios (`mac80211_hwsim`: hostapd runs a WPA2 network `TestNet` on one, NetworkManager drives the other, and a NixOS profile `home` for a network out of range), two PipeWire null sinks, an mpv tile playing a test pattern and a terminal tile, with a 20 s screensaver delay, and checks: the screensaver comes over the launcher after the delay and the key that ends it launches nothing; a playing video keeps it away; it comes over an app without video too; Up and Left reach the gear and OK opens the page; turning the screensaver off and standby to 15 min are saved and restart `swayidle` with the new timeouts; a smaller resolution is applied, asked about and kept (and not reverted); OK switches the default sink between the two; connecting to `TestNet` with the password typed on the on-screen keyboard (NetworkManager has it, no log or file of the user does), forgetting it only after a second OK, and the NixOS profile staying; About; and after a reboot the saved standby, screensaver and resolution apply again. It saves screenshots of each step.

## On-screen keyboard

One keyboard for every app (aspect `keyboard`, part of `kiosk`; `tv-keyboard/`). When a text field gets focus, a keyboard slides up at the bottom of the screen: a QWERTY grid with ⇧, ?123 (digits and symbols), space, ⌫ and Done, and above it the field's text with its cursor (dots for passwords), so typing stays readable when the keyboard covers the field. The D-pad moves the highlight (holding repeats), OK types, Back closes the keyboard and the next Back goes to the app; OK on the still focused field opens it again. Done sends Return (submits the form) and closes it. ⇧ once is one capital, twice caps lock; it changes letters only (ß and symbols stay, and a one-shot ⇧ waits for the next letter). Number, phone and PIN fields open on the digits. A real keyboard keeps typing into the app while it is open; Home and hold-Back work as always. With no text field focused the keyboard intercepts nothing.

How it works: `tv-keyboardd` (Rust, user unit `tv-keyboardd`) is the Wayland input method (`zwp_input_method_v2` in sway). A text field enabling text input (`zwp_text_input_v3`) shows the keyboard; while a field is focused the daemon holds sway's input method keyboard grab, so the remote's keys reach the keyboard and not the app. Text is committed through the input method; ⌫, Done and every key the keyboard does not use (arrows and Back once closed, a real keyboard's keys) go to the app through a virtual keyboard (`zwp_virtual_keyboard_v1`). The panel is Quickshell (user unit `tv-keyboard`, QML in `tv-keyboard/qml/`, linked at `/etc/tv/keyboard-shell`): a layer-shell surface on the overlay layer without keyboard focus, mapped only while the keyboard is shown, fed over `$TV_KEYBOARD_SOCKET` (`%t/tv-keyboard.sock`, set for both units; JSON lines; `tv-keyboardd state` prints the current state). The daemon grabs the keys only while a shell that can draw is connected: with the panel down or restarting, the remote goes to the app. `tv-keyboardd` is `Type=notify` with a 10 s watchdog, so a hung daemon is restarted (and its grab released). It draws with `tv.launcher.theme` (font, colours, focus ring and scale, motion) and `tv.keyboard.size` (`/etc/tv/keyboard.json`, read at start; the activation script `tv-keyboard-restart` restarts both units when a switch changes it or the QML).

| Option | Default | Meaning |
| --- | --- | --- |
| `tv.keyboard.enable` | `true` | run the keyboard |
| `tv.keyboard.layout` | `"us"` | the XKB layout whose letters the grid shows (`"de"`, `"fr"`, `"cz"`, `"ru"`, …), generated from xkeyboard-config at build time: the three letter rows as on the keyboard, other letters of the layout (`ß`, `é`) on the shortest row or a row of their own above, the layout's currency on the symbols page; an unknown layout fails the build. The space bar shows the language, Done is translated for the common layouts |
| `tv.keyboard.variant` | `""` | the XKB variant (`"dvorak"`, `"nodeadkeys"`) |
| `tv.keyboard.size.*` | see the option reference above | key, gap, label and preview sizes in pixels of a 1080p screen |
| `tv.keyboard.chromiumFlags` | read-only | the Chromium flags that turn on its Wayland text input (`--enable-wayland-ime --wayland-text-input-version=3`), empty when disabled |
| `tv.keyboard.optOut` | read-only | environment assignments that keep an app off the system keyboard (`QT_IM_MODULE=compose GTK_IM_MODULE=gtk-im-context-simple`); use as `env ${config.tv.keyboard.optOut} <command>` |
| `tv.keyboard.hidePreview` | `[ ]` | app ids (sway `app_id`) whose fields get no preview line, for toolkits that do not report password fields or report stale text (Moonfin sets its own) |
| `tv.keyboard.backspaceIsBack` | `[ ]` | app ids (sway `app_id`) that take a Backspace key as Back even in a text field: for them the keyboard's ⌫ and a real keyboard's Backspace delete through the input method (`delete_surrounding_text`), which the app does not see as a key (Moonfin sets its own) |

Apps: Qt 6 and GTK apps use it without configuration (Qt's default Wayland input context, GTK's `wayland` IM module; Flutter goes through GTK). Chromium needs `tv.keyboard.chromiumFlags` on its command line. YouTube (`youtube.com/tv`) draws its own D-pad keyboard for search (the TV web app turns on `enableYtlrKeyboardForSearch`, and there is no switch to a system keyboard; not checked in a VM, which has no network), so its tile has no IME flags; Moonfin uses it too (its `native` keyboard style, see Moonfin below); Plain Qt `TextInput`s work as they are.

Qt Quick (6.12) keeps text input enabled when the focus moves from a text field to an item without text in the same window, so the keyboard would not learn that the field was left. A Qt Quick text field should tell Qt: `onActiveFocusChanged: Qt.callLater(() => Qt.inputMethod.update(Qt.ImQueryInput))` (as `tests/keyboard-qt.qml` does). As a safety net, once the keyboard is closed, Up, Down or Back (which usually leave the field) make a tap on OK go to the app until a field asks for the keyboard or reports a change; holding OK always opens it. sway relays a field's content type only when the client sends it together with enabling text input, which Qt skips when a field is focused again; such fields count as secret and the preview shows dots. The preview shows the field's text as the app reports it (Chromium, GTK; Qt only for fields that had text when focused), edited as the keyboard types.

### Typing from a phone

For long passwords: while the keyboard is open, a small QR code sits right of the keys, with its address under it (`192.168.1.20:8765/k7m3x9qp`). Scan it with the phone (or type the address into its browser): a page with one text field (hidden like a password, Show reveals it), Send and Send + Enter. The text is typed into the field that has the keyboard, exactly as if typed on it (input method commit), so it works wherever the keyboard does (Qt, GTK/Moonfin, Chromium); Send + Enter also presses Return like Done. Text can be sent again from the same page (the next field, say), as long as the keyboard came back within the linger time. Line breaks and other control characters are dropped; at most 4 KB.

How it works: `tv-keyboardd` itself serves the page (no other daemon), on `tv.keyboard.phone.port` (firewall opened for that port only). It listens only while the keyboard is shown and for `linger` seconds after it was hidden; then the port is closed. The address carries a one-time code of 8 characters (about 40 bits, from `/dev/urandom`): every request must carry it, a text uses it up (the reply tells the page the next code, which the panel's QR code also shows), a new listening period starts with a new one, and 5 wrong codes replace it, so codes cannot be guessed. Peers outside `allowFrom` are disconnected before anything is read; requests are rate limited (20 per 10 s), bodies capped at 4 KB, connections dropped after 10 s. The text is never logged (the journal says only `phone: text from <address> typed`), and the page sets `no-store`, a strict CSP and no referrer. The address in the QR code is the first private IPv4 address of the TV (192.168.x first, then 172.16/12, then 10/8); set `host` when that is the wrong one (or a name like `tv.local` if the phones resolve it).

Plain HTTP: the text crosses the LAN unencrypted (Wi-Fi encryption protects it from outsiders, but not from other devices on the same network that can see the traffic). A self-signed HTTPS certificate would make phones show a full-page warning on every scan and protects nothing without pinning, so the TV keeps HTTP; the one-time code keeps others from typing into the TV, and a captured code is already used up. Do not use it on networks you do not trust; `tv.keyboard.phone.enable = false;` turns it off. It does not work out of the trial VM (QEMU's user network hides it from the LAN).

| Option | Default | Meaning |
| --- | --- | --- |
| `tv.keyboard.phone.enable` | `true` | offer typing from a phone |
| `tv.keyboard.phone.port` | `8765` | TCP port of the page (opened in the firewall) |
| `tv.keyboard.phone.linger` | `120` | seconds the server stays up after the keyboard was hidden |
| `tv.keyboard.phone.allowFrom` | private ranges (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `fc00::/7`, `fe80::/10`) | address ranges (CIDR) phones may connect from; e.g. `["192.168.1.0/24"]` for the home subnet only |
| `tv.keyboard.phone.host` | `null` | host in the QR code; `null` finds the TV's LAN address |

`nix build .#checks.x86_64-linux.keyboard-phone` runs a TV and a phone machine: the phone reads the address from the keyboard's state (and the QR code on screen is decoded and compared), loads the page, sends text into a Qt field, a Qt password field and a Chromium page (with and without Enter), and checks that wrong and used codes are refused, that nothing is typed without a focused field, that the port closes after the linger time, and that the text is in no log.

`nix build .#checks.x86_64-linux.keyboard` types into a Qt field, a password field and a Chromium page with the D-pad (also the generated `de` layout), covers Home, a stopped panel and a killed daemon, and saves screenshots at 1440p and 1080p; `checks.tv-keyboard` and `checks.tv-keyboard-lint` run the daemon's unit tests and clippy.

## Trial VM

Build and start from the repo root (the disk `tv-vm.qcow2` is created in the current directory, so logins persist across runs):

```
nix run .#nixosConfigurations.tv-vm.config.system.build.vm
```

The VM opens as a normal window (GTK, GL accelerated, 8 GB RAM, 4 cores, 16 GB disk, PipeWire audio). The TV session inside is fullscreen. Sway pins the VM output to 2560x1440 at scale 4/3 (`modules/vm/display.nix`, `tv.display`), so the UI is laid out like 1080p but rendered sharp on a WQHD monitor; QEMU scales it to the window, so the TV UI keeps a 16:9 layout whatever the window size.

The guest journal (system and apps) is exported live to `vm-logs/journal.log` in the directory you started the VM from; it restarts empty on each boot.

The remote is passed through by USB id (taken from `tv.remote.ids`; `nix run .#tv-vm` hands the device node to you, asking for sudo once per plug). QEMU needs write access to its device node once per plug:

```
lsusb -d 1915:1001
sudo chown $USER /dev/bus/usb/<bus>/<device>
```

While the VM holds the remote, the desktop does not receive its keys.

## Moonfin

Moonfin (`pkgs/moonfin.nix`, upstream `_system-libs` release tarball, libmpv playback) is a Jellyfin, Emby and Plex client that runs natively on Wayland (GTK 3). Every launch, the tile's wrapper sets three keys in `~/.local/share/org.moonfin.linux/shared_preferences.json`:

| Key | Value | Effect |
| --- | --- | --- |
| `flutter.pref_interface_layout` | `tv` | the leanback TV layout with D-pad focus, the same as Settings > Appearance > Interface Layout > TV |
| `flutter.window_fullscreen` | `true` | starts fullscreen |
| `flutter.pref_keyboard_style` | `native` | text fields use the system keyboard (`tv-keyboardd`, through GTK's text input): OK on a field opens it, Done moves to the next field or button, Back closes it. Moonfin's TV dialogs keep room for it, so the field stays visible above it; its dialogs take a Backspace key as Back (closing the keyboard), so the keyboard deletes through the input method there (`tv.keyboard.backspaceIsBack`); the keyboard shows no preview line for Moonfin (`tv.keyboard.hidePreview`), because Flutter does not mark password fields and GTK reports the previous field's text when a field is entered. `docked` is Moonfin's own D-pad keyboard |

Changing these settings inside the app does not stick, because the wrapper sets them again on the next launch.

Signing in: on the first screen, choose Add Server.

- Jellyfin: Server Address, then Quick Connect. The TV shows a code and a QR code; approve the code in another signed-in Jellyfin client (Settings > Quick Connect). Username and password also work.
- Plex: there is no separate Plex tile; Plex is used through Moonfin. Choose Sign in with Plex. The TV shows a 4-character PIN and a QR code for `plex.tv/link`; enter the PIN there and Moonfin lists the account's servers. Email and password are also offered.
- Emby: Server Address, or Emby Connect.

Chromium apps run natively on Wayland (`--ozone-platform=wayland`), so XWayland is not needed. YouTube's Chromium runs without the session bus (`DBUS_SESSION_BUS_ADDRESS` points nowhere, passwords stay in its basic store): with the bus, Chromium moves itself into a systemd scope of its own (`app-org.chromium.Chromium-<pid>.scope`, for the XDG portal), out of its `tv-app-youtube` unit, which then ends; the `launch` check asserts it stays.

## Moonlight

Moonlight (`moonlight-qt` from nixpkgs, `pkgs/moonlight.nix` adds its app id, tile colour and the PNG of the logo it ships; aspect `moonlight` in `modules/apps/moonlight/`) streams games from a PC running [Sunshine](https://github.com/LizardByte/Sunshine). The tile runs `moonlight-tv`, which copies `/etc/tv/moonlight.conf` to `~/.config/Moonlight Game Streaming Project/Moonlight.conf` only when that file does not exist yet, so everything changed in Moonlight's settings stays. Delete the file to get the defaults back. The UI is drawn 1.5 times larger (`QT_SCALE_FACTOR`) with the normal-sized Material controls.

| Key | Value | Effect |
| --- | --- | --- |
| `width`, `height`, `fps` | `1920`, `1080`, `60` | stream 1080p60 |
| `videocfg` | `2` (`tv.moonlight.codec`; `"h264"` gives `1`, recommended on a Raspberry Pi) | HEVC; H.264 on the Pis, which decode in software (see Pi 5) |
| `videodec` | `0` | hardware decoding when available (auto) |
| `uidisplaymode` | `1` | maximized; sway makes it fullscreen. Fullscreen (`2`) would ask sway for the real screen before the app is ready and push the launcher out of fullscreen |
| `capturesyskeys` | `0` | the stream does not grab system keys, so Home still reaches sway |
| `quitAppAfter` | `false` | ending a stream leaves the game running on the PC (Home must not lose progress) |

Sway also disables keyboard-shortcut inhibition for Moonlight's windows (`modules/apps/moonlight/sway.nix`), so Home works during a stream whatever the settings say.

Remote: arrows move between PCs and games, OK opens, Back goes back (at the top level it asks "Are you sure you want to quit?", OK quits to the launcher). During a stream every key goes to the PC (Back is Escape there); hold Back or press Home to end the stream. The tile has `background = false` (a frozen stream would only time out on the PC), so Home stops `tv-app-moonlight` instead of freezing it, and Moonlight handles that SIGTERM by ending the stream cleanly before it exits. Inside Moonlight the stream also ends with Ctrl+Alt+Shift+Q or, on a gamepad, Start+Select+L1+R1. Moonlight's toolbar (Add PC, Help, Settings) and its settings page are reached with Tab, so while a Moonlight window has the focus the remote's Next key is Tab and Previous is Shift+Tab (from the PC grid: Next once is Add PC, three times is Settings; OK opens, Back returns). This is keyd's per-app mapping: the user service `tv-keyd-apps` runs `keyd-application-mapper`, which follows the focused window and applies `~/.config/keyd/app.conf` (linked to the store by `modules/apps/moonlight/keys.nix`) with `keyd bind`; for that the user is in the group `keyd`, and the keyd service may switch to it (`CAP_SETGID`). Other apps keep Next and Previous as media keys. A gamepad's D-pad also moves through everything. PCs on the local network show up by themselves (mDNS).

Pairing with Sunshine:

1. Install Sunshine on the PC, open its web UI (`https://<pc>:47990`) and create the admin login.
2. On the TV, open Moonlight. The PC appears with a lock; select it and press OK. The TV shows "Please enter NNNN on your host PC".
3. In the Sunshine web UI, open PIN, enter the 4 digits and a name for the TV. The dialog closes and the PC's games appear.
4. If the PC does not appear, check that UDP 5353 (mDNS) and the Sunshine ports (TCP 47984, 47989, 48010; UDP 47998-48000) are open on the PC, or add it by hand: Next, OK, its IP address.

`nix build .#checks.x86_64-linux.moonlight` starts the tile, checks the window is fullscreen on the screen, the seeded settings, that a changed setting and a known PC stay, picks a PC served by a fake Sunshine (`tests/fake-sunshine.py`) with the arrows and OK and reads the PIN dialog, opens Settings and Add PC with the remote's Next key, and leaves with Back, Home and hold Back.

## ZDF

The ZDF tile (`modules/apps/zdf.nix`) runs ZDF's HbbTV app (`tv.zdf.url`, default `https://new-hbbtv.zdf.de/`) in Chromium, the same way as YouTube: kiosk, Wayland, no session bus (so Chromium stays in `tv-app-zdf`), its own profile in `~/.local/share/tv/zdf`. The stream is plain MP4/HLS without DRM. Arrows and OK work as they come.

The app is drawn for a fixed 1280x720 stage and recognises desktop Chromium as its "browser" platform, whose back key is Backspace (keyCode 8; on HbbTV TVs it is VK_BACK, 461), so Escape does nothing in it. A small unpacked extension (`pkgs/zdf-remote.nix`, `pkgs/zdf-remote.js`, loaded with `--load-extension`, run in the page's own world before any page script) fixes both: it sets CSS `zoom` on the root element to fit the 1280x720 stage to the window (recomputed on resize, so it fills any screen size or scale), and turns Escape (the remote's Back tap) into a Backspace key event with keyCode 8 before the app sees it. Hold Back and Home still return to the launcher. Its index page also leaves out dash.js, which only the DASH entry page (`/dash.html`) loads, so live channels (MPEG-DASH through Media Source) failed with "Cannot read properties of undefined (reading 'events')" while on-demand MP4 played; the extension fetches `/dash.html`, finds its dash.js script and runs it before the app starts.

`nix build .#checks.x86_64-linux.zdf` has no network, so it points `tv.zdf.url` at a local 1280x720 fixture page (`tests/fixtures/zdf/`) that behaves like the browser-platform app (arrows move the focus, OK opens, keyCode 8 goes back): it checks the window is fullscreen in its own unit, that the stage's corner is at the screen's corner, focus moves, OK starts an H.264/AAC MP4 `<video>` that plays (autoplay and codecs as in the tile), dash.js borrowed from the fixture's `dash.html` is there, Back arrives as keyCode 8 and goes back inside the page, and Home returns to the launcher.

## Phone (screen mirroring)

The Phone tile shows an Android phone's screen, sent by [ScreenStream](https://github.com/dkrivoruchko/ScreenStream) (open source; Google Play or F-Droid) in its RTSP client mode. On the TV, `mediamtx` (user unit `tv-phone-receiver`, aspect `phone` in `modules/apps/phone/`) receives the stream at `rtsp://<tv>:8554/phone`; the firewall opens TCP 8554 and nothing else (RTSP over TCP only, its local API stays on 127.0.0.1:9997). Only addresses in private ranges (10/8, 172.16/12, 192.168/16, link-local, IPv6 ULA and link-local) may publish, and only to `phone`.

The tile (`pkgs/tv-phone.py`) keeps one mpv window open: while nothing is published it shows how to connect, with the TV's address (the source address of its default route); once the stream is there it plays it with mpv's low-latency settings (`--profile=low-latency --cache=no`, RTSP over TCP, none of `tv.mpv.cache`), and when the phone stops it goes back to the instructions. Frames are shown on the phone's clock and dropped when the TV cannot show them all (not `--untimed`: a player slower than the phone then falls further and further behind, until mediamtx drops packets, "reader is too slow", and the picture breaks up). Back (Escape) or Home leaves; the tile has `background = false`, so nothing keeps decoding off screen. On Home the tile quits mpv itself (SIGTERM, SIGKILL after 2 s), so the unit stops at once.

Turning the phone: ScreenStream keeps its RTSP session and restarts its encoder at the new size; the new SPS/PPS come in band (before every key frame, one a second), with a new RTP sequence number and SSRC. mediamtx logs the jump as "N RTP packets lost" and mpv as "bad cseq"; FFmpeg drops the first packet after the jump (the SPS/PPS), so the picture is wrong for up to a second, then switches to the new size: portrait centred between black bars, landscape across the screen. A hardware decoder may not follow (on the Pi 3, `v4l2m2m-copy` reinitialises on a source change), so the tile watches mpv: a playback time that stops moving for 4 s while the phone streams (10 s after loading) reloads the stream, and an mpv that does not answer on its IPC socket for 6 s is killed and started again, its window put back where the old one was.

| Option | Default | Effect |
| --- | --- | --- |
| `tv.phone.show` | `true` | a phone that starts streaming opens the Phone tile by itself (mediamtx `runOnAvailable` runs `tv-launch phone`), whatever is on screen |
| `tv.phone.password` | `null` | when set, publishing needs the user `phone` and this password (RTSP basic auth). It is stored in the Nix store, so it keeps out strangers on the LAN, not people who can read the TV's disk |

Phone setup (once):

1. Install ScreenStream.
2. In its settings, set the stream mode to RTSP, then Mode: Client (the phone connects to the TV).
3. Server URL: `rtsp://<tv-ip>:8554/phone`, the address the Phone tile shows. If ScreenStream offers a transport protocol, choose TCP.
4. With `tv.phone.password` set: turn on authentication, user `phone`, the password.
5. Start the stream and allow screen capture. The TV switches to the Phone tile and shows the phone. Stop the stream on the phone to end; the TV shows the instructions again until Back or Home.

`nix build .#checks.x86_64-linux.phone` boots the TV and a second machine as the phone: the tile shows the instructions while nothing streams and Back leaves it; publishing without the password is refused; publishing with `ffmpeg` (RTSP over TCP, H.264) opens the tile by itself and the screen shows the video (not black); stopping it brings the instructions back. Then `tests/phone-rotate.py` publishes like ScreenStream (one RTSP session; STAP-A SPS/PPS before each key frame, as its `H264Packet` does) in portrait 720x1280 and turns the phone twice: a new encoder, sequence number and SSRC, no new session. The TV shows each new size (mpv's `video-params`; black bars or none on a screenshot) and moving within 20 s, with mpv's "bad cseq" in the journal and no reload. Holding the frames back gets the stream reloaded; stopping mpv (SIGSTOP, as a hung decoder would) gets it killed, started again and back on screen. Home returns to the launcher and stops the tile in under 10 s, with no mpv left and no SIGKILL from systemd.

## Cast (DLNA)

The TV is a DLNA / UPnP media renderer named "TV" (`tv.cast.name`): apps on the phone that "play to" a DLNA TV find it on the local network and send it the URL of a video, a song or a picture, which the TV fetches and plays itself (the phone may lock its screen). The renderer is `pkgs/tv-cast.py` (user unit `tv-cast-renderer`, aspect `cast` in `modules/apps/cast/`), built on the `async-upnp-client` library (the one Home Assistant uses to control DLNA TVs): SSDP discovery, the MediaRenderer device with AVTransport, RenderingControl and ConnectionManager, and LastChange events. It does not play anything itself; it hands the URL to mpv in the Cast tile, over mpv's JSON IPC socket.

gmrender-resurrect (`services.gmediarender`) was not used: it plays through its own GStreamer pipeline in its own service, and the launcher only shows windows that belong to an app's unit (`tv-app-<id>`), so its video could not be brought on screen like an app; it also takes only a sink element name, so no fullscreen settings.

When a phone presses Play, the renderer runs `tv-launch cast`: the Cast tile (mpv, `background = false`) comes up fullscreen and plays. Pause, seek, stop, volume and mute from the phone go to mpv; the position goes back to the phone. When the video ends or the phone stops, the tile waits 2 s for another video (apps switch videos with Stop, a new URL and Play), then mpv quits and the launcher comes back. Back (Escape) or Home stops the cast and the phone sees it stopped. OK pauses and resumes, Left/Right seek. Opened by hand, the tile says how to cast and waits.

| Option | Default | Effect |
| --- | --- | --- |
| `tv.cast.name` | `"TV"` | the name phones show |
| `tv.cast.port` | `49494` | the renderer's HTTP port (description, control, events) |
| `tv.cast.interface` | `null` | the network interface to announce on; by default the one with the default route (the renderer restarts when the address changes) |

The firewall opens UDP 1900 (SSDP) and the HTTP port.

Apps that cast to it (Android): BubbleUPnP (choose "TV" as the renderer; plays local files, cloud storage and DLNA media servers), Web Video Caster (DLNA mode; videos from web pages), LocalCast, Yatse (Kodi remote, "stream to" a renderer). Apps that only speak Google Cast (YouTube, Netflix) do not see it.

`nix build .#checks.x86_64-linux.cast` boots the TV and a second machine as the phone, which serves a test video over HTTP and drives the TV with async-upnp-client's DLNA control point (`tests/cast-control.py`: SSDP search, subscribe, SetAVTransportURI, Play, Pause, Stop): the phone finds "TV"; the tile opened by hand shows the instructions and Back leaves; casting brings the tile up fullscreen with the video on screen (not black) and the phone sees PLAYING and the position; Pause works; Stop, a new URL and Play at once keep the tile playing the new video; Stop returns to the launcher, and so does a video that ends; Home during a cast stops it and the phone sees STOPPED.

## Display and rendering

Aspect `display` (`modules/kiosk/display.nix`), part of `kiosk`:

| Option | Default | Meaning |
| --- | --- | --- |
| `tv.display.mode` | `null` (recommended on a Raspberry Pi: `"1920x1080@60Hz"`) | sway's `output * mode`; `null` keeps the screen's preferred mode. On a 4K TV a 1080p signal costs the TV nothing to upscale, while sway, Chromium, the launcher and mpv then draw a quarter of the pixels. Give the refresh rate: without it sway picks the highest at that size (often 120 Hz). A mode the screen does not offer falls back to its preferred one |
| `tv.display.output` | `null` | the screen with the picture: a sway output name (`swaymsg -t get_outputs`) or a list, the first connected one wins; the other screens are turned off. `null`: an external screen (HDMI, DisplayPort) before a laptop's own panel (eDP, LVDS, DSI), by connector name. A screen plugged in or out picks again (`tv-launcherd` follows sway's output events; the launcher's workspace moves along), and Settings → Display can choose another one |
| `tv.ui.renderLoop` | `"threaded"` (aspect `vm-display`: `"basic"`) | Qt Quick's render loop for the launcher, the keyboard and Qt apps that take `tv.ui.environment`. `threaded` renders, and draws an app's embedded video, on a thread of its own, so work in the UI thread does not cost frames; `basic` is for virtio-gl, which does not throttle frames to the display. Animations follow the clock either way (`QSG_USE_SIMPLE_ANIMATION_DRIVER`), so a missed frame skips ahead instead of slowing the animation down |

`tv.youtube.h264Only` (default `false`; recommended on a Raspberry Pi) loads a small extension (`pkgs/youtube-h264.{nix,js}`, like h264ify) into the YouTube Chromium that answers "no" for VP8, VP9 and AV1 in `MediaSource.isTypeSupported`, `canPlayType` and `mediaCapabilities.decodingInfo`, so YouTube streams H.264, which a CPU decodes several times more cheaply; YouTube offers H.264 up to 1080p. `nix build .#checks.x86_64-linux.youtube` checks the answers on a local page (and, as a control, that Chromium itself still reports VP9 from a worker, which the extension does not reach). `tv.youtube.url` (default `https://www.youtube.com/tv`) is the page the tile opens.

## Diagnosis: `tv-diag`

Every Pi and PC host (aspects `raspberry` and `pc` include aspect `diag`, `modules/hardware/diag.nix`, script in `pkgs/tv-diag.sh`) has `tv-diag`, a read-only report without secrets (no environment, Wi-Fi SSID dropped, `apikey`/`token`/`password` values redacted). Run it on the first boot of new hardware and attach it to bug reports:

```
ssh root@<host> tv-diag > tv-diag.txt
ssh root@<host> TV_DIAG_SINCE=-6h TV_DIAG_LINES=60 tv-diag > tv-diag.txt
```

It starts with a summary: `ok` for what works, `!!` for what to look at, `--` for information. For example: the model, CPU and RAM; the GL renderer (`!!` for llvmpipe or a SwiftShader fallback in Chromium); the hardware video decoders (VA-API profiles on a PC, V4L2 decoders on a Pi, `!!` without any); the screen and its CEC address from the EDID; whether the TV answers over CEC (`!!` with the usual menu names of CEC when it does not); the PipeWire output; whether the remote (`tv.remote.ids`) is connected; the gateway ping; under-voltage and throttling (Pi); the CPU package's power draw (RAPL, PC); OOM kills, I/O errors, failed units and core dumps.

The details follow: `vcgencmd get_throttled` with its bits decoded (under-voltage, frequency cap, throttling, now and since boot) plus temperature, clocks, voltage and the firmware's `arm_freq`/`core_freq`/`gpu_mem` (Pi); DMI vendor, product and firmware (PC); sleep states and suspend/resume lines; CPU governor and frequency, load and pressure (PSI); memory, zram, swap, earlyoom kills and kernel OOM kills; the top processes by CPU and by RSS; the GL driver (`eglinfo` surfaceless), the launcher's renderer (the launcher runs with `QSG_INFO=1`) and the GPU/GL/hwdec lines of the apps' logs; `vainfo` per render node and the compressed formats of every V4L2 device; every connector with status and the EDID's manufacturer, product, CEC address and TMDS limits, sway's outputs and windows; every CEC adapter (`cec-ctl`) with a topology scan of the bus (`cec-ctl -S`: it polls every address and asks the devices for name, vendor and power state; the only thing tv-diag sends) and the CEC lines of tv-power, tv-volume and tv-cec-address; the sound cards, the ELD of HDMI sinks (what the TV says it can play) and PipeWire's devices and sinks; input devices, keyd's matches and the remote's USB wakeup; addresses, Wi-Fi bit rate, signal and power saving, gateway ping; the root mount, the disks, the SD card, `vmstat` (I/O wait, swapping) and I/O errors; failed system and user units; the last problems of every `tv-app-*`, `tv-launcher*`, `tv-keyboard*` unit, app exits and core dumps; boot time. `TV_DIAG_SINCE` (default `-2d`) and `TV_DIAG_LINES` (default 25) bound the journal excerpts.

`checks.x86_64-linux.cec-pulse8` runs it in the VM: the summary has the CEC answer of the emulated TV, the screen with its CEC address, and the `!!` lines a VM must have (no video decoder, llvmpipe).

## PC

An x86_64 PC or laptop with Intel or AMD graphics. `nixosModules.pc`:

| Setting | Why |
| --- | --- |
| `hardware.graphics` with `intel-media-driver` (iHD, Broadwell and later) and `intel-vaapi-driver` (i965, older); AMD through Mesa | video decoding through VA-API (`vainfo` shows what the GPU decodes) |
| `tv.chromium.flags`: `--enable-features=AcceleratedVideoDecodeLinuxGL` | Chromium (YouTube, ZDF) decodes on the GPU; off by default on Linux |
| `tv.mpv.flags`: `--hwdec=auto-safe` | mpv (Phone, Cast) decodes on the GPU where it can, in software otherwise |
| logind ignores the lid and the sleep keys | a laptop on a shelf keeps running with its lid closed; standby is `tv.power`'s |
| firmware, microcode, initrd modules for NVMe, SATA, USB, SD and virtio | one image boots on most PCs, and in a VM |

`nixosModules.pc-image` makes the configuration a UEFI disk image (nixpkgs' `disk-image.nix`): root and ESP by label, systemd-boot with the removable-media loader (no NVRAM entry needed), and a root partition that grows to the disk on first boot. `nix build .#nixosConfigurations.<host>.config.system.build.image`, write `result/nixos-tv.img` to the disk with `dd` and boot; the same configuration updates the box later with `nixos-rebuild`. It replaces `hardware-configuration.nix`: do not use both. `checks.x86_64-linux.pc-image` boots the image with OVMF on a larger disk and waits for the launcher.

Not verified on real hardware yet: VA-API decoding in Chromium and mpv, laptops with the lid closed, switching from a laptop panel to HDMI and back (tested with two virtual screens), NVIDIA (not supported: no VA-API through Mesa). The screen: `tv.display.output` (Display and rendering). CEC: below.

### CEC on a PC

A PC's HDMI port almost never carries CEC. Two ways to get it, both found by `tv.volume.cec`/`tv.power.cec` like the Pi's HDMI (`volume.mode = "cec"`, `device = null`):

- A DisplayPort (or USB-C) to HDMI adapter that passes CEC through (DP-CEC tunnelling; few adapters support it, and few say so): the kernel's `drm_dp_cec` makes it a `/dev/cec*` with the screen's physical address. Nothing to configure.
- A Pulse-Eight USB-CEC adapter between the PC and the TV: `nixosModules.pc` builds its kernel driver (the NixOS kernel leaves USB CEC drivers off), and udev starts `inputattach --pulse8-cec` when it is plugged in (`tv-pulse8-cec@ttyACM0`; ModemManager leaves it alone). It does not see the EDID, so tv-cec sets its physical address from the EDID of the screen showing the picture (the connected, enabled output other than a laptop panel; `journalctl --user -u tv-power` shows `tv-cec: /dev/cec0: physical address 1.0.0.0 from …`). A TV that hides its EDID while off is picked up when the daemons probe again (every 60 s). After a hot-plug (another HDMI port, another TV) `tv-cec-address.service` (started by udev, `modules/kiosk/power.nix`) sets the address from the new EDID, and tv-power follows it; a screen that is gone leaves the address as it was.

`checks.x86_64-linux.cec-pulse8` emulates the adapter on a pty (`tests/pulse8-emulator.py`, the real driver and inputattach on the other side) and gives the screen an HDMI EDID at 1.0.0.0 (`drm.edid_firmware`): the adapter gets that address, claims playback address 4 and makes our input the active source. A new EDID at 2.0.0.0 and a hot-plug (bochs-display reads the EDID on every probe; a synthetic uevent stands in for the hot-plug a VM cannot report) move it to 2.0.0.0, and the TV routing there, not to the old address, wakes the box. Not verified with a real adapter, a DP-CEC adapter or a TV.

## Raspberry Pi 5

The Pi 5's GPU (V3D 7.1, GLES 3.1) handles the kiosk at 1080p; video decoding is the limit: it has an HEVC decoder only (no H.264, VP9 or AV1), and only Raspberry Pi's FFmpeg fork can drive it (V4L2 request API). Build the host with nixos-raspberrypi's `lib.nixosSystem` and its `raspberry-pi-5.base` and `raspberry-pi-5.display-vc4` modules plus `nixosModules.raspberry` (see Use it in your own flake). Recommended settings:

| Setting | Why |
| --- | --- |
| `tv.display.mode = "1920x1080@60Hz"` | a 4K TV upscales a 1080p signal for free; the Pi then composites, rasterizes and scans out a quarter of the pixels |
| `tv.youtube.h264Only = true` | Chromium decodes on the CPU; H.264 is the cheapest |
| `tv.mpv.flags = ["--profile=fast"]` | mpv's `fast` profile for Phone and Cast: bilinear scaling, no dithering, no linear-light or HDR peak passes |
| `tv.moonlight.codec = "h264"` | Moonlight decodes on the CPU too (nixpkgs' FFmpeg has no v4l2-request for the HEVC block) |
| zram swap (50 % of RAM), `vm.swappiness = 100`, `vm.page-cluster = 0` | frozen background apps are compressed in RAM instead of pushing out the app on screen; 2 and 4 GB boards need it most |
| `powerManagement.cpuFreqGovernor = "schedutil"` | the Pi kernel boots with `ondemand`, which samples the load and ramps up late |
| `tv.volume.mode = "cec"` | volume keys (and standby) over HDMI-CEC |

What to expect (not measured on hardware yet):

- YouTube: H.264 up to 1080p, decoded on the CPU (1080p30 comfortably; 1080p60 should hold on four A76 cores). Without `h264Only`, VP9/AV1 1080p60 in software is likely to drop frames.
- Cast, Phone (mpv) and Moonfin (libmpv): H.264 up to 1080p60 in software. HEVC is decoded in software too (nixpkgs' FFmpeg has no V4L2 request API): 1080p is fine, 4K HEVC is not, unless `tv.raspberry.hevc.enable` (below). Moonfin keeps its own libmpv.
- Moonlight: the same FFmpeg limit, so H.264 (`videocfg=1`); hardware HEVC needs moonlight-qt built against the Raspberry Pi FFmpeg.
- Launcher and keyboard: GPU-rendered at 60 Hz with every effect on (no `lite`).
- Chromium cold start is slow on a Pi; apps stay frozen in the background (`background.max = 3`), so only the first start of each pays it. Recommend the 8 GB Pi 5.
- Chromium's GPU blocklist has no entry for V3D, so it should composite and rasterize on the GPU; check `tv-diag` (GPU lines of the apps) for a SwiftShader or software fallback on the real board.

Build the image with `nix build .#nixosConfigurations.<host>.config.system.build.sdImage`.

### Hardware HEVC: `tv.raspberry.hevc.enable`

Off by default. On, the mpv of Phone and Cast is nixpkgs' mpv built against Raspberry Pi's FFmpeg fork (nixos-raspberrypi's `ffmpeg_8-headless`, configured with `--enable-v4l2-request`, the API of the Pi 4 and 5 HEVC decoder) and starts with `--hwdec=drm-copy` (decoded frames are copied back to RAM, which works with any video output; `tv.mpv.flags = ["--hwdec=drm"]` tries the zero-copy path instead). FFmpeg, its headers and every other dependency come from nixos-raspberrypi's and NixOS' caches; mpv itself is not in any cache and is built for aarch64 (under emulation on an x86 machine: `boot.binfmt.emulatedSystems = ["aarch64-linux"]`; it takes a while, once per mpv or FFmpeg update). `tv.mpv.package` holds the mpv the tiles start, for a different build.

On the box: `tv-diag` lists the HEVC decoder (a `video: V4L2 decoder … S265` line in the summary) and, after a video played, `mpv: Using hardware decoding (drm-copy)`. Not verified on hardware: whether `drm-copy` or `drm` is the better choice on the Pi 5, and how 4K HEVC plays.

## Raspberry Pi 3 (limited)

A Raspberry Pi 3 Model B (1 GB, VideoCore IV) runs the same kiosk with nixos-raspberrypi's `raspberry-pi-3.base` (vendor kernel, firmware, U-Boot) and its `sd-image`, but only with care. Settings that worked on a trial box:

| Area | Settings |
| --- | --- |
| memory | zram swap (100 % of RAM, zstd), `vm.swappiness = 180`, `vm.page-cluster = 0` (no swap readahead, as usual for zram), earlyoom, `tv.launcher.background.max = 1` |
| video | config.txt `gpu_mem=128` and `vc4-kms-v3d,cma-256`, `tv.display.mode = "1920x1080@60Hz"`, `tv.mpv.flags = ["--hwdec=v4l2m2m-copy" "--vo=gpu"]` (libplacebo, behind mpv's default `gpu-next`, needs GLES 3.0 and the Pi 3 has only GLES 2.0), `tv.moonlight.codec = "h264"` |
| CPU | governor `performance` (stock clocks, 1.2 GHz), `dtoverlay=disable-bt`, kernel console log level 4; overclock only with care (below) |
| look | `tv.launcher.lite = true` |
| browser | `tv.chromium.flags` (below), `tv.youtube.h264Only = true` |
| streaming | mpv cache for Cast (`tv.mpv.cache`); not for Phone, a live mirror |
| Moonfin | leave it out of `tv.launcher.apps` or try `tv.moonfin.environment.GDK_GL = "gles"` |
| services | no ModemManager, systemd-oomd, xdg portals or documentation |
| network | Wi-Fi power saving off (`networking.networkmanager.wifi.powersave = false`) |
| logs | persistent journal capped at 64 MB (16 MB in RAM) |
| audio | WirePlumber rule preferring the HDMI sink |

Options made for it (all defaults keep other hosts unchanged): `tv.chromium.flags` (YouTube and ZDF), `tv.mpv.flags` (Phone and Cast), `tv.mpv.cache` (Cast only), `tv.moonlight.codec` (`auto`, `h264`, `hevc`), `tv.launcher.softwareRendering` (sets `QT_QUICK_BACKEND=software` for every user unit: launcher, keyboard, Moonlight), `tv.launcher.lite` (see below), `tv.moonfin.environment` (variables for Moonfin only).

#### Why these settings

- `performance`: the Pi kernel's default governor varies between configs (Raspberry Pi OS switches to `ondemand` at boot); with `performance` the A53s stay at 1.2 GHz. Stock clocks; an overclock (config.txt `arm_freq=1300`, `over_voltage=4` through `hardware.raspberry-pi.config.all.options`) needs a heatsink and a 5.1 V / 2.5 A supply; under-voltage throttles to 600 MHz, which is worse than no overclock; check `tv-diag`.
- `disable-bt`: nixos-raspberrypi sets `enable_uart=1`; on a Pi 3 with Bluetooth on the PL011 that puts the console on the mini UART, which pins the VPU core clock to 250 MHz instead of 400. Without Bluetooth (the remote is a USB dongle) the console gets the PL011 and the core clock is free.
- Lite launcher (`tv.launcher.lite`, `modules/kiosk/launcher/lite.nix`): sets, as `mkDefault`s, `theme.effects.{glow,shadows,smoothShapes} = false` (no glow layers behind the focused card or over the backdrop, no stacked shadow rectangles, no text shadows, Qt Quick Shapes with the plain geometry renderer instead of the per-pixel curve shader, which matters on full-screen gradient fills on vc4) and `theme.motion.{focus,fade,backdrop,wallpaper} = 0` (wallpaper switches without cross-fade, focus and backdrop change instantly, the keyboard panel appears without sliding), and `wallpaper.interval = "1h"`. Wallpapers are decoded at the output size anyway, and the clock already updates once a minute. Other hosts keep every effect (`theme.effects.*` default to `true`).
- Chromium: the GPU blocklist has no entry for vc4 (only llvmpipe/softpipe disable GPU on Linux), so Chromium composites on the GPU over GLES 2.0. `--disable-gpu-compositing` is not set: on a Pi 3 it is reported to cost about a third of YouTube's frames. `--ignore-gpu-blocklist` would change nothing. Added: no background networking or component updates (less Wi-Fi and CPU at startup), no first-run work, a 64 MB disk cache. Not `--disable-features` (it would override ZDF's).
- Moonfin: its Flutter engine (statically checked: Skia over GL through GTK, with the GLES 2 copy-shader fallback when `glBlitFramebuffer` is missing) can run on GLES 2.0, but GTK 3 on Wayland asks for a desktop GL 3.2 context first, and vc4 offers desktop GL 2.1 only. `GDK_GL=gles` makes GTK create a GLES context. If Moonfin still does not start (`tv-diag` shows the error), try llvmpipe: `tv.moonfin.environment.LIBGL_ALWAYS_SOFTWARE = "1";` on the host (slow: the UI and the video then render on the CPU).
- earlyoom: with one app alive at a time there is never a frozen app to kill first, so killing an app always means the one on screen. It therefore fires late (`-m 4 -s 5`: under 4 % RAM and 5 % zram free) and prefers app processes (`chromium`, `mpv`, `moonlight`, `moonfin-bin`, `kodi.bin`, whole names), avoiding sway, Quickshell (`qs`), the daemons, PipeWire, D-Bus, NetworkManager, sshd and the keyring. systemd-oomd is off so only one killer acts.
- mpv cache (Cast): `cache=yes`, 64 MiB forward and 16 MiB back buffer (mpv's defaults are 150 and 50 MiB, too much for 1 GB), 20 s readahead, and after a stall it waits 3 s of buffer before resuming instead of stuttering.
- Wi-Fi power saving (brcmfmac) adds latency and stalls streams; off.

Memory: one app alive at a time (`background.max = 1`): Home freezes it and opening it again is instant, but opening a different app stops it. With 2, a frozen Chromium (300 to 450 MB with YouTube TV) next to Moonlight or a player plus sway and the launcher (about 150 MB, see Idle cost) does not fit into the roughly 850 MB left after `gpu_mem`; zram would hold part of it, but thawing would then page in for seconds. Not measured on a Pi 3 yet: try `max = 2` once the trial runs, watching `free -m` and `zramctl`.

Qt Quick: Qt 6 runs on OpenGL ES 2.0 (vc4), so the launcher uses the GPU. If the launcher comes up black or crashes, set `tv.launcher.softwareRendering = true;` on the host.

### Pi 3 limits

- 1 GB RAM: one app at a time; Chromium cold starts are slow (10 to 20 s); earlyoom stops the largest browser or player before the system thrashes.
- YouTube decodes VP9 in software on four Cortex-A53 cores: 480p to 720p is realistic, 1080p stutters. Choose 720p in the YouTube player settings.
- H.264 is decoded in hardware (V4L2 M2M, `v4l2m2m-copy`) for Phone and Cast up to 1080p; HEVC, VP9 and AV1 have no hardware decoder and are too heavy for the CPU at 1080p. Moonlight streams H.264 (`videocfg=1`).
- Output is 1080p at most (HDMI 1.3); a 4K TV gets 1080p.
- GPU: OpenGL ES 2.0 only; no Vulkan, so mpv uses `--vo=gpu`; Chromium may fall back to software compositing.
- Moonfin (Flutter + libmpv) runs with `GDK_GL=gles` on the Pi 3 (see above; not yet confirmed on the device) and uses its own hardware decoding setting.
- 100 Mbit Ethernet and 2.4 GHz Wi-Fi only: high-bitrate files (over about 40 Mbit/s) may buffer.
