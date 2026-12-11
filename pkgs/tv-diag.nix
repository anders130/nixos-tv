{
    writeShellApplication,
    coreutils,
    gawk,
    gnugrep,
    gnused,
    iproute2,
    iputils,
    iw,
    jq,
    mesa-demos,
    procps,
    raspberrypi-utils,
    sway,
    systemd,
    util-linux,
    swaySock,
    user ? "tv",
}:
writeShellApplication {
    name = "tv-diag";
    runtimeInputs = [coreutils gawk gnugrep gnused iproute2 iputils iw jq mesa-demos procps raspberrypi-utils sway systemd util-linux];
    text = ''
        set +o errexit +o pipefail
        lines=''${TV_DIAG_LINES:-25}
        since=''${TV_DIAG_SINCE:--2d}

        section() { printf '\n===== %s =====\n' "$*"; }
        try() { "$@" 2>&1 || printf '(%s failed: %s)\n' "$1" "$?"; }
        redact() {
            sed -E \
                -e 's/((api_?key|apikey|token|password|passwd|psk|secret|authorization|cookie)["'"'"']?[=: ]+["'"'"']?)[^ &",;]+/\1<redacted>/Ig' \
                -e '/^[[:space:]]*SSID:/d'
        }
        journal() { journalctl --no-pager -q -o short --since "$since" "$@" 2>&1 | redact; }

        if [ "$(id -u)" -ne 0 ]; then
            echo "tv-diag: run as root (ssh root@<host> tv-diag)" >&2
            exit 1
        fi

        section "system"
        try uname -srm
        try uptime
        readlink /run/current-system || true
        tr -d '\0' < /proc/device-tree/model 2>/dev/null && echo
        echo "boots in journal: $(journalctl --list-boots --no-pager 2>/dev/null | wc -l)"

        section "power and throttling (vcgencmd)"
        if raw=$(vcgencmd get_throttled 2>&1); then
            echo "$raw"
            value=$(( ''${raw#*=} ))
            for bit in "0:under-voltage NOW" "1:ARM frequency capped NOW" "2:throttled NOW" "3:soft temperature limit NOW" \
                "16:under-voltage has occurred since boot" "17:ARM frequency capping has occurred" "18:throttling has occurred" "19:soft temperature limit has occurred"; do
                if (( value >> ''${bit%%:*} & 1 )); then echo "  !! ''${bit#*:}"; fi
            done
            (( value == 0 )) && echo "  ok: no under-voltage or throttling since boot"
        else
            echo "$raw"
        fi
        for what in "measure_temp" "measure_clock arm" "measure_clock core" "measure_clock v3d" "measure_volts core" "get_mem arm" "get_mem gpu"; do
            # shellcheck disable=SC2086
            printf '%-20s %s\n' "$what" "$(vcgencmd $what 2>&1)"
        done
        vcgencmd get_config int 2>&1 | grep -E '^(arm_freq|core_freq|gpu_freq|v3d_freq|over_voltage|gpu_mem|enable_uart|force_turbo|temp_limit)=' || true
        journal -k -g 'voltage|throttl' | tail -n 10

        section "cpu"
        for cpu in /sys/devices/system/cpu/cpu[0-9]*/cpufreq; do
            echo "$(basename "$(dirname "$cpu")"): governor=$(cat "$cpu/scaling_governor") cur=$(( $(cat "$cpu/scaling_cur_freq") / 1000 ))MHz min=$(( $(cat "$cpu/scaling_min_freq") / 1000 )) max=$(( $(cat "$cpu/scaling_max_freq") / 1000 ))"
        done
        for zone in /sys/class/thermal/thermal_zone*; do
            [ -r "$zone/temp" ] && echo "$(cat "$zone/type"): $(( $(cat "$zone/temp") / 1000 )) C"
        done
        cat /proc/loadavg
        for pressure in cpu memory io; do
            printf '%-7s %s\n' "$pressure" "$(head -n 1 "/proc/pressure/$pressure" 2>/dev/null)"
        done

        section "memory"
        try free -m
        grep -E '^(MemAvailable|Cached|Shmem|CmaTotal|CmaFree|SwapCached)' /proc/meminfo
        try zramctl
        try swapon --show
        echo "swappiness=$(cat /proc/sys/vm/swappiness) page-cluster=$(cat /proc/sys/vm/page-cluster)"
        echo "-- earlyoom kills and kernel OOM (since $since)"
        journal -u earlyoom -g 'sending|killing|kill' | tail -n "$lines"
        journal -k -g 'out of memory|oom-kill|oom_reaper' | tail -n "$lines"

        section "top processes by CPU"
        ps -eo pid,user,pcpu,pmem,rss,etime,comm --sort=-pcpu | head -n 15
        section "top processes by memory (RSS kB)"
        ps -eo pid,user,pcpu,pmem,rss,etime,comm --sort=-rss | head -n 15

        section "GPU / GL"
        ls -l /dev/dri 2>&1 || true
        grep -h . /sys/class/drm/card*/device/uevent 2>/dev/null | grep -E '^(DRIVER|OF_NAME)=' | sort -u || true
        try eglinfo -B -p surfaceless | grep -iE 'renderer|version|vendor' | head -n 12
        echo "-- launcher (QSG_INFO)"
        journal _SYSTEMD_USER_UNIT=tv-launcher.service -g 'renderer|GL_|vendor|version|backend|rhi' | tail -n 12
        echo "-- apps: GL/GPU lines"
        journal -g 'gpu|egl|opengl|gles|glx|renderer|vaapi|v4l2|hwdec|software render|llvmpipe|swiftshader|blitframebuffer|VO:' _UID="$(id -u ${user})" | tail -n "$lines"

        section "display (sway)"
        runuser -u ${user} -- swaymsg -s ${swaySock} -r -t get_outputs 2>&1 \
            | jq -r '.[]? | "\(.name) active=\(.active) mode=\(.current_mode.width)x\(.current_mode.height)@\(.current_mode.refresh / 1000)Hz scale=\(.scale) adaptive_sync=\(.adaptive_sync_status)"' 2>&1 || true
        runuser -u ${user} -- swaymsg -s ${swaySock} -r -t get_tree 2>&1 \
            | jq -r '.. | objects | select(.pid? and .pid > 0) | "window: \(.app_id // .window_properties?.class // "?") pid=\(.pid) visible=\(.visible) \(.rect.width)x\(.rect.height)"' 2>&1 || true

        section "network"
        ip -brief address 2>&1 | grep -v '^lo' || true
        for dev in /sys/class/net/*/wireless; do
            dev=$(basename "$(dirname "$dev")")
            echo "-- $dev"
            iw dev "$dev" link 2>&1 | redact | grep -vE '^\s*$' || true
            iw dev "$dev" get power_save 2>&1 || true
        done
        cat /proc/net/wireless 2>/dev/null || true
        gateway=$(ip route show default 2>/dev/null | awk '{print $3; exit}')
        if [ -n "$gateway" ]; then
            echo "-- ping gateway"
            ping -c 10 -i 0.2 -q "$gateway" 2>&1 | tail -n 2 || true
        fi

        section "storage (SD card)"
        findmnt -no SOURCE,FSTYPE,OPTIONS / || true
        df -h / /boot/firmware 2>/dev/null || true
        for disk in /sys/block/mmcblk*; do
            [ -e "$disk" ] || continue
            echo "$(basename "$disk"): $(cat "$disk/device/name" 2>/dev/null) $(cat "$disk/device/date" 2>/dev/null) speed: $(grep -E 'clock|timing' /sys/kernel/debug/mmc0/ios 2>/dev/null | tr -s ' ' | paste -sd' ')"
        done
        echo "-- vmstat 1 5 (wa = I/O wait %, si/so = swap in/out)"
        vmstat -w 1 5 || true
        journal -k -g 'mmc|I/O error|EXT4-fs (error|warning)' | tail -n 10
        journalctl --disk-usage 2>&1 || true

        section "failed units"
        systemctl --failed --no-legend --no-pager 2>&1 || true
        systemctl --user -M ${user}@ --failed --no-legend --no-pager 2>&1 || true

        section "tv apps (last problems per unit)"
        mapfile -t units < <(journalctl --no-pager --since "$since" -F _SYSTEMD_USER_UNIT 2>/dev/null | grep -E '^(tv-app-|tv-launcher|tv-keyboard)' | sort)
        for unit in "''${units[@]}"; do
            echo "-- $unit"
            journal _SYSTEMD_USER_UNIT="$unit" -g 'error|fail|fatal|crash|abort|segfault|killed|cannot|unable|timeout|warn' | tail -n 12
        done
        echo "-- app exits"
        journal _UID="$(id -u ${user})" -g 'tv-app-.*(Main process exited|Failed with result|Consumed|Deactivated|core-dump|dumped core)' | tail -n "$lines"
        journal -t systemd-coredump | tail -n 10

        section "boot"
        try systemd-analyze
        systemd-analyze blame --no-pager 2>/dev/null | head -n 12 || true
        journal -b -p err | tail -n "$lines"
    '';
}
