# tv-diag: a read-only report of the box for the first boot on new hardware
# and for bug reports, without secrets (no environment, Wi-Fi SSID dropped,
# apikey/token/password values redacted). A summary of what works and what
# does not comes first, the details follow. The only thing it sends is CEC
# polls and queries (which devices are on the bus, the TV's power state).

set +o errexit +o pipefail
lines=${TV_DIAG_LINES:-25}
since=${TV_DIAG_SINCE:--2d}
summary=()

section() { printf '\n===== %s =====\n' "$*"; }
try() { "$@" 2>&1 || printf '(%s failed: %s)\n' "$1" "$?"; }
good() { summary+=("ok  $*"); }
bad() { summary+=("!!  $*"); }
info() { summary+=("--  $*"); }
redact() {
    sed -E \
        -e 's/((api_?key|apikey|token|password|passwd|psk|secret|authorization|cookie)["'"'"']?[=: ]+["'"'"']?)[^ &",;]+/\1<redacted>/Ig' \
        -e '/^[[:space:]]*SSID:/d'
}
journal() { journalctl --no-pager -q -o short --since "$since" "$@" 2>&1 | redact; }
as_user() { runuser -u "$user" -- env XDG_RUNTIME_DIR="/run/user/$(id -u "$user")" "$@"; }

system_info() {
    section "system"
    try uname -srm
    try uptime
    readlink /run/current-system || true
    local model
    if [[ -r /proc/device-tree/model ]]; then
        model=$(tr -d '\0' </proc/device-tree/model)
    else
        model=$(cat /sys/class/dmi/id/sys_vendor /sys/class/dmi/id/product_name /sys/class/dmi/id/product_version 2>/dev/null | grep -v -i -E '^(default string|to be filled|not specified|system product name|system version)?$' | paste -sd' ')
        echo "board: $(cat /sys/class/dmi/id/board_vendor /sys/class/dmi/id/board_name 2>/dev/null | paste -sd' ')"
        echo "firmware: $(cat /sys/class/dmi/id/bios_vendor /sys/class/dmi/id/bios_version /sys/class/dmi/id/bios_date 2>/dev/null | paste -sd' ')"
    fi
    echo "model: ${model:-unknown}"
    local cpu
    cpu=$(grep -m1 -E '^(model name|Model)\s*:' /proc/cpuinfo | cut -d: -f2- | sed 's/^ //')
    [[ -n $cpu ]] || cpu=$(lscpu 2>/dev/null | grep -m1 'Model name' | cut -d: -f2- | sed 's/^ *//')
    echo "cpu: $cpu ($(nproc) cores)"
    local ram
    ram=$(awk '/^MemTotal/ { printf "%.1f GB", $2 / 1048576 }' /proc/meminfo)
    echo "ram: $ram"
    info "${model:-unknown model}, $cpu, $ram RAM, $(uname -r)"
    echo "boots in journal: $(journalctl --list-boots --no-pager 2>/dev/null | wc -l)"
}

power_info() {
    if command -v vcgencmd >/dev/null; then
        section "power and throttling (vcgencmd)"
        local raw value
        if raw=$(vcgencmd get_throttled 2>&1); then
            echo "$raw"
            value=$((${raw#*=}))
            for bit in "0:under-voltage NOW" "1:ARM frequency capped NOW" "2:throttled NOW" "3:soft temperature limit NOW" \
                "16:under-voltage has occurred since boot" "17:ARM frequency capping has occurred" "18:throttling has occurred" "19:soft temperature limit has occurred"; do
                if ((value >> ${bit%%:*} & 1)); then
                    echo "  !! ${bit#*:}"
                    bad "power: ${bit#*:} (power supply, cooling)"
                fi
            done
            if ((value == 0)); then
                echo "  ok: no under-voltage or throttling since boot"
                good "power: no under-voltage or throttling since boot"
            fi
        else
            echo "$raw"
        fi
        for what in "measure_temp" "measure_clock arm" "measure_clock core" "measure_clock v3d" "measure_volts core" "get_mem arm" "get_mem gpu"; do
            # shellcheck disable=SC2086
            printf '%-20s %s\n' "$what" "$(vcgencmd $what 2>&1)"
        done
        vcgencmd get_config int 2>&1 | grep -E '^(arm_freq|core_freq|gpu_freq|v3d_freq|over_voltage|gpu_mem|enable_uart|force_turbo|temp_limit)=' || true
        journal -k -g 'voltage|throttl' | tail -n 10
    fi

    section "power"
    # Intel RAPL (AMD Zen too): the energy counter of the CPU package (cores,
    # GPU, memory controller), over 5 s of whatever the box is doing now.
    local rapl
    for rapl in /sys/class/powercap/intel-rapl:0 /sys/class/powercap/amd-rapl:0; do
        [[ -r $rapl/energy_uj ]] || continue
        local first second
        first=$(cat "$rapl/energy_uj")
        sleep 5
        second=$(cat "$rapl/energy_uj")
        if ((second >= first)); then
            local watts
            watts=$(awk -v d=$((second - first)) 'BEGIN { printf "%.1f", d / 5000000 }')
            echo "$(cat "$rapl/name"): $watts W (5 s average, CPU package only; the wall plug adds the rest)"
            info "power: CPU package $watts W now (RAPL)"
        fi
        break
    done
    echo "sleep states: $(cat /sys/power/state 2>/dev/null) (mem: $(cat /sys/power/mem_sleep 2>/dev/null))"
    journal -g 'PM: suspend (entry|exit)|ACPI: PM: Waking' | tail -n 10
}

cpu_info() {
    section "cpu"
    local cpu zone
    for cpu in /sys/devices/system/cpu/cpu[0-9]*/cpufreq; do
        [[ -e $cpu ]] || continue
        echo "$(basename "$(dirname "$cpu")"): governor=$(cat "$cpu/scaling_governor") cur=$(($(cat "$cpu/scaling_cur_freq") / 1000))MHz min=$(($(cat "$cpu/scaling_min_freq") / 1000)) max=$(($(cat "$cpu/scaling_max_freq") / 1000))"
    done
    for zone in /sys/class/thermal/thermal_zone*; do
        [[ -r $zone/temp ]] && echo "$(cat "$zone/type"): $(($(cat "$zone/temp") / 1000)) C"
    done
    cat /proc/loadavg
    for pressure in cpu memory io; do
        printf '%-7s %s\n' "$pressure" "$(head -n 1 "/proc/pressure/$pressure" 2>/dev/null)"
    done
}

memory_info() {
    section "memory"
    try free -m
    grep -E '^(MemAvailable|Cached|Shmem|CmaTotal|CmaFree|SwapCached)' /proc/meminfo
    try zramctl
    try swapon --show
    echo "swappiness=$(cat /proc/sys/vm/swappiness) page-cluster=$(cat /proc/sys/vm/page-cluster)"
    echo "-- earlyoom kills and kernel OOM (since $since)"
    local kills
    kills=$(journal -u earlyoom -g 'sending|killing|kill'; journal -k -g 'out of memory|oom-kill|oom_reaper')
    [[ -z $kills ]] || bad "memory: processes were killed for lack of memory (see memory)"
    tail -n "$lines" <<<"$kills"

    section "top processes by CPU"
    ps -eo pid,user,pcpu,pmem,rss,etime,comm --sort=-pcpu | head -n 15
    section "top processes by memory (RSS kB)"
    ps -eo pid,user,pcpu,pmem,rss,etime,comm --sort=-rss | head -n 15
}

gpu_info() {
    section "GPU / GL"
    ls -l /dev/dri 2>&1 || true
    grep -h . /sys/class/drm/card*/device/uevent 2>/dev/null | grep -E '^(DRIVER|OF_NAME|PCI_ID)=' | sort -u || true
    local egl renderer
    egl=$(eglinfo -B -p surfaceless 2>&1)
    grep -iE 'renderer|version|vendor' <<<"$egl" | head -n 12
    renderer=$(grep -m1 -i 'renderer:' <<<"$egl" | cut -d: -f2- | sed 's/^ //')
    if [[ -z $renderer ]]; then
        bad "GL: no renderer (eglinfo found no GPU)"
    elif grep -qiE 'llvmpipe|softpipe|swrast' <<<"$renderer"; then
        bad "GL: software rendering ($renderer)"
    else
        good "GL: $renderer"
    fi
    echo "-- launcher (QSG_INFO)"
    journal _SYSTEMD_USER_UNIT=tv-launcher.service -g 'renderer|GL_|vendor|version|backend|rhi' | tail -n 12
    echo "-- apps: GL/GPU lines"
    local apps
    apps=$(journal -g 'gpu|egl|opengl|gles|glx|renderer|vaapi|v4l2|hwdec|software render|llvmpipe|swiftshader|blitframebuffer|VO:' _UID="$(id -u "$user")")
    tail -n "$lines" <<<"$apps"
    if grep -qi 'swiftshader' <<<"$apps"; then
        bad "Chromium: SwiftShader (software GL) seen in the apps' logs"
    fi
    local hw
    hw=$(grep -oE 'Using hardware decoding \([^)]*\)' <<<"$apps" | sort -u | paste -sd' ')
    [[ -z $hw ]] || good "mpv: $hw"
}

video_info() {
    section "video decoding"
    local node vainfo profiles found=0
    if command -v vainfo >/dev/null; then
        for node in /dev/dri/renderD*; do
            [[ -e $node ]] || continue
            echo "-- VA-API on $node"
            vainfo=$(vainfo --display drm --device "$node" 2>&1)
            grep -E 'Driver version|VAProfile.*VAEntrypointVLD' <<<"$vainfo"
            profiles=$(grep -oE 'VAProfile(MPEG2|H264|HEVC|VP8|VP9|AV1|VC1|JPEG)[A-Za-z0-9]*[[:space:]]*:[[:space:]]*VAEntrypointVLD' <<<"$vainfo" | sed -E 's/VAProfile(MPEG2|H264|HEVC|VP8|VP9|AV1|VC1|JPEG).*/\1/' | sort -u | paste -sd' ')
            if [[ -n $profiles ]]; then
                good "video: VA-API decodes $profiles ($node)"
                found=1
            fi
        done
    fi
    local video name formats
    for video in /dev/video*; do
        [[ -e $video ]] || continue
        name=$(v4l2-ctl -d "$video" --info 2>/dev/null | grep -m1 'Card type' | cut -d: -f2- | sed 's/^ //')
        # A memory-to-memory decoder takes compressed formats on its output
        # queue (H264; S264/S265 are the stateless slice formats of the
        # Pi 5's HEVC decoder).
        formats=$(v4l2-ctl -d "$video" --list-formats-out 2>/dev/null | grep -oE "'(H264|HEVC|S264|S265|VP80|VP90|AV1F|MPG2|MJPG)'" | tr -d "'" | sort -u | paste -sd' ')
        echo "$video: ${name:-?}${formats:+ decodes $formats}"
        if [[ -n $formats ]]; then
            good "video: V4L2 decoder $name: $formats ($video)"
            found=1
        fi
    done
    ((found)) || bad "video: no hardware decoder found (software decoding only)"
}

display_info() {
    section "display"
    local connector name edid product address modes
    for connector in /sys/class/drm/card*-*; do
        [[ -e $connector/status ]] || continue
        name=${connector##*/}
        echo "-- $name: $(cat "$connector/status") $(cat "$connector/enabled" 2>/dev/null) dpms=$(cat "$connector/dpms" 2>/dev/null)"
        (($(wc -c <"$connector/edid" 2>/dev/null || echo 0) > 0)) || continue
        edid=$(edid-decode "$connector/edid" 2>&1)
        grep -E '^\s*(Manufacturer|Model|Made in|Display Product Name|Source physical address|Maximum TMDS|Max TMDS Character Rate|Supports YCbCr 4:2:0|DTD 1|Speaker Allocation)' <<<"$edid" | sed 's/^ */  /'
        modes=$(wc -l <"$connector/modes")
        echo "  modes: $modes, first: $(head -n 1 "$connector/modes")"
        product=$(grep -m1 'Display Product Name' <<<"$edid" | cut -d: -f2- | tr -d "'" | sed 's/^ //')
        address=$(grep -m1 'Source physical address' <<<"$edid" | cut -d: -f2- | sed 's/^ //')
        if [[ $(cat "$connector/status") == connected ]]; then
            info "screen: ${product:-unnamed} on $name${address:+, CEC address $address}"
        fi
    done
    grep -qx connected /sys/class/drm/card*-*/status 2>/dev/null || bad "display: no screen connected"
    echo "-- sway"
    as_user swaymsg -s "$swaySock" -r -t get_outputs 2>&1 |
        jq -r '.[]? | "\(.name) active=\(.active) power=\(.power) mode=\(.current_mode.width)x\(.current_mode.height)@\(.current_mode.refresh / 1000)Hz scale=\(.scale) adaptive_sync=\(.adaptive_sync_status) \(.make) \(.model)"' 2>&1 || true
    as_user swaymsg -s "$swaySock" -r -t get_tree 2>&1 |
        jq -r '.. | objects | select(.pid? and .pid > 0) | "window: \(.app_id // .window_properties?.class // "?") pid=\(.pid) visible=\(.visible) \(.rect.width)x\(.rect.height)"' 2>&1 || true
}

cec_info() {
    section "CEC"
    local adapter details address logical scan
    local adapters=(/dev/cec[0-9]*)
    if [[ ! -e ${adapters[0]} ]]; then
        echo "no CEC adapter (/dev/cec*)"
        if ((cec)); then
            bad "CEC: no adapter (a PC needs a Pulse-Eight USB-CEC or a DisplayPort-to-HDMI adapter with CEC)"
        fi
        return
    fi
    for adapter in "${adapters[@]}"; do
        echo "-- $adapter"
        details=$(cec-ctl -d "$adapter" 2>&1)
        grep -E '^\s*(Driver|Adapter|Capabilities|Physical Address|Logical Address|OSD Name|CEC Version|Connector Info|Card)' <<<"$details" | sed 's/^\s*/  /'
        address=$(cec-ctl -s -d "$adapter" -x 2>/dev/null)
        logical=$(cec-ctl -s -d "$adapter" -l 2>/dev/null)
        if [[ $address == f.f.f.f || -z $address ]]; then
            bad "CEC: $adapter has no physical address (no screen on it, a TV that hides its EDID while off, or the wrong HDMI port)"
            continue
        fi
        if [[ -z $logical || $logical == 15 ]]; then
            bad "CEC: $adapter at $address has no logical address (nothing configured it: is tv-power running?)"
            continue
        fi
        # Polls every address and asks each device for its name, vendor and
        # power state.
        echo "  -- devices on the bus"
        scan=$(timeout 30 cec-ctl -s -d "$adapter" -S 2>&1)
        awk '{ print "  " $0 }' <<<"$scan"
        if grep -q 'System Information for device 0 (TV)' <<<"$scan"; then
            local power vendor
            power=$(awk '/device 0 \(TV\)/ { tv = 1 } tv && /Power Status/ { sub(/.*: /, ""); print; exit }' <<<"$scan")
            vendor=$(awk '/device 0 \(TV\)/ { tv = 1 } tv && /Vendor ID/ { sub(/.*: /, ""); print; exit }' <<<"$scan")
            [[ $power != Tx,* ]] || power=""
            [[ $vendor != Tx,* ]] || vendor=""
            good "CEC: the TV answers on $adapter (we are $address, logical $logical; TV vendor ${vendor:-?}, power ${power:-?})"
        else
            bad "CEC: no answer from the TV on $adapter at $address (CEC off in the TV's menu? Anynet+, Bravia Sync, SimpLink, Viera Link, EasyLink)"
        fi
    done
    echo "-- tv-power and tv-volume"
    journal _UID="$(id -u "$user")" -g 'CEC|tv-cec' | tail -n "$lines"
    journal -u tv-cec-address -u 'tv-pulse8-cec@*' | tail -n 10
}

audio_info() {
    section "audio"
    cat /proc/asound/cards 2>&1
    # ELD: what the TV (or receiver) on an HDMI port says it can play.
    local eld monitor
    for eld in /proc/asound/card*/eld#*; do
        [[ -r $eld ]] || continue
        grep -q '^monitor_present[[:space:]]*1' "$eld" || continue
        monitor=$(awk '/^monitor_name/ { $1 = ""; sub(/^ /, ""); print }' "$eld")
        echo "-- $eld: ${monitor:-?}"
        grep -E '^(eld_valid|connection_type|sad[0-9]+_coding_type|sad[0-9]+_channels)' "$eld" | sed 's/^/  /'
    done
    echo "-- PipeWire"
    local status sink
    status=$(as_user wpctl status 2>&1)
    sed -n '/^Audio/,/^Video/p' <<<"$status" | grep -vE '^\s*$|^Video'
    sink=$(as_user wpctl inspect @DEFAULT_AUDIO_SINK@ 2>/dev/null | grep -m1 'node.description' | cut -d'"' -f2)
    if [[ -z $sink || $sink == *Dummy* ]]; then
        bad "audio: no output (PipeWire has no sink)"
    else
        good "audio: plays on $sink"
    fi
}

input_info() {
    section "input"
    awk '/^I:/ { id = $3 " " $4 } /^N:/ { sub(/^N: Name=/, ""); print id "  " $0 }' /proc/bus/input/devices | sed 's/Vendor=//; s/Product=/:/; s/ :/:/'
    echo "-- keyd"
    journal -u keyd -g 'DEVICE: match' | tail -n 10
    if [[ -n $remote ]]; then
        local vendor=${remote%%:*} product=${remote##*:}
        if grep -qiE "Vendor=$vendor Product=$product" /proc/bus/input/devices; then
            good "remote: $remote connected"
            local usb
            for usb in /sys/bus/usb/devices/*; do
                [[ $(cat "$usb/idVendor" 2>/dev/null):$(cat "$usb/idProduct" 2>/dev/null) == "$remote" ]] || continue
                echo "remote $remote: USB wakeup $(cat "$usb/power/wakeup" 2>/dev/null)"
            done
        else
            bad "remote: $remote not connected (dongle unplugged, or a different remote: tv.remote.ids)"
        fi
    fi
}

network_info() {
    section "network"
    ip -brief address 2>&1 | grep -v '^lo' || true
    local dev
    for dev in /sys/class/net/*/wireless; do
        [[ -e $dev ]] || continue
        dev=$(basename "$(dirname "$dev")")
        echo "-- $dev"
        iw dev "$dev" link 2>&1 | redact | grep -vE '^\s*$' || true
        iw dev "$dev" get power_save 2>&1 || true
    done
    cat /proc/net/wireless 2>/dev/null || true
    local gateway
    gateway=$(ip route show default 2>/dev/null | awk '{print $3; exit}')
    if [[ -n $gateway ]]; then
        echo "-- ping gateway"
        local ping
        ping=$(ping -c 10 -i 0.2 -q "$gateway" 2>&1 | tail -n 2)
        echo "$ping"
        local loss
        loss=$(grep -oE '[0-9.]+% packet loss' <<<"$ping")
        if [[ $loss == 0%* ]]; then
            good "network: gateway answers ($(grep -oE '= [0-9.]+/[0-9.]+' <<<"$ping" | cut -d/ -f2) ms average)"
        else
            bad "network: gateway ${loss:-does not answer}"
        fi
    else
        bad "network: no default route"
    fi
}

storage_info() {
    section "storage"
    findmnt -no SOURCE,FSTYPE,OPTIONS / || true
    df -h / /boot /boot/firmware 2>/dev/null | awk '!seen[$0]++' || true
    lsblk -d -o NAME,MODEL,SIZE,TRAN,ROTA 2>/dev/null | grep -v '^zram' || true
    local disk
    for disk in /sys/block/mmcblk*; do
        [[ -e $disk ]] || continue
        echo "$(basename "$disk"): $(cat "$disk/device/name" 2>/dev/null) $(cat "$disk/device/date" 2>/dev/null) speed: $(grep -E 'clock|timing' /sys/kernel/debug/mmc0/ios 2>/dev/null | tr -s ' ' | paste -sd' ')"
    done
    echo "-- vmstat 1 5 (wa = I/O wait %, si/so = swap in/out)"
    vmstat -w 1 5 || true
    local errors
    errors=$(journal -k -g 'mmc.*error|I/O error|EXT4-fs (error|warning)|nvme.*(timeout|error)')
    [[ -z $errors ]] || bad "storage: I/O errors in the kernel log (see storage)"
    tail -n 10 <<<"$errors"
    journalctl --disk-usage 2>&1 || true
}

units_info() {
    section "failed units"
    local failed
    failed=$( (systemctl --failed --no-legend --no-pager --plain; systemctl --user -M "$user@" --failed --no-legend --no-pager --plain) 2>/dev/null | awk '{print $1}' | paste -sd' ')
    if [[ -n $failed ]]; then
        echo "$failed"
        bad "failed units: $failed"
    else
        echo "none"
    fi

    section "tv apps (last problems per unit)"
    local units unit
    mapfile -t units < <(journalctl --no-pager --since "$since" -F _SYSTEMD_USER_UNIT 2>/dev/null | grep -E '^(tv-app-|tv-launcher|tv-keyboard)' | sort)
    for unit in "${units[@]}"; do
        echo "-- $unit"
        journal _SYSTEMD_USER_UNIT="$unit" -g 'error|fail|fatal|crash|abort|segfault|killed|cannot|unable|timeout|warn' | tail -n 12
    done
    echo "-- app exits"
    journal _UID="$(id -u "$user")" -g 'tv-app-.*(Main process exited|Failed with result|Consumed|Deactivated|core-dump|dumped core)' | tail -n "$lines"
    local dumps
    dumps=$(journal -t systemd-coredump)
    [[ -z $dumps ]] || bad "crashes: core dumps since $since (see tv apps)"
    tail -n 10 <<<"$dumps"

    section "boot"
    try systemd-analyze
    systemd-analyze blame --no-pager 2>/dev/null | head -n 12 || true
    journal -b -p err | tail -n "$lines"
}

if [[ $(id -u) -ne 0 ]]; then
    echo "tv-diag: run as root (ssh root@<host> tv-diag)" >&2
    exit 1
fi

report=$(mktemp)
trap 'rm -f "$report"' EXIT
{
    system_info
    power_info
    cpu_info
    memory_info
    gpu_info
    video_info
    display_info
    cec_info
    audio_info
    input_info
    network_info
    storage_info
    units_info
} >"$report" 2>&1

section "summary (ok: works, !!: look at this, --: for information)"
printf '%s\n' "${summary[@]}"
cat "$report"
