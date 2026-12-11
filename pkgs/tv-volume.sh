route=""
refused=""
dev=""
target=""
monitor=""
followed=""
held=""
probed=0
current=0
repeat_at=0
alive_until=0
last=""
last_at=0

log() {
    echo "$*" >&2
}

now() {
    current=${EPOCHREALTIME/[.,]/}
}

seconds() {
    printf '%d.%06d' $(($1 / 1000000)) $(($1 % 1000000))
}

unusable() {
    local next=pipewire
    dev=""
    target=""
    [[ $fallback == 1 ]] || next=off
    if [[ $route != "$next" ]]; then
        if [[ $next == pipewire ]]; then
            log "CEC volume unavailable ($1), using local PipeWire volume"
        else
            log "CEC volume unavailable ($1), fallback disabled, volume keys do nothing"
        fi
    fi
    route=$next
}

follow() {
    [[ -z $monitor ]] || kill "$monitor" 2>/dev/null
    cec-ctl -s -d "$dev" -W 2>/dev/null > >(awk -v answer="$answerPower" '
        /^Received from .*: FEATURE_ABORT / { abort = 1; next }
        abort && /abort-msg/ { if ($0 ~ /0x44/) { print "refused"; fflush() } abort = 0; next }
        answer && /^Received from .*: GIVE_DEVICE_POWER_STATUS / { match($0, /\(([0-9]+) to/, from); print "power", from[1]; fflush() }
    ' >&3) &
    monitor=$!
    followed=$dev
}

probe() {
    local logical candidate
    probed=$SECONDS
    dev=$(cec_adapter) || {
        unusable "no connected CEC adapter"
        return
    }
    logical=$(cec_claim "$dev" "$osdName") || {
        if (($? == 2)); then
            unusable "cannot configure $dev as a playback device"
        else
            unusable "$dev has no logical address"
        fi
        return
    }
    target=""
    for candidate in ${targets[$targetName]}; do
        if cec_transmit "$candidate" -P >/dev/null; then
            target=$candidate
            break
        fi
    done
    [[ -n $target ]] || {
        unusable "no answer from logical address ${targets[$targetName]// / or }"
        return
    }
    follow
    [[ $route == cec ]] || log "CEC volume on $dev (logical address $logical) to logical address $target"
    route=cec
}

pipewire() {
    # shellcheck disable=SC2086
    wpctl ${localArgs[$1]}
}

press() {
    local error
    case $route in
        cec)
            error=$(cec_transmit "$target" --user-control-pressed "ui-cmd=${ui[$1]}") && return
            unusable "$error"
            [[ $route != pipewire ]] || pipewire "$1"
            ;;
        pipewire) pipewire "$1" ;;
    esac
}

release() {
    local error
    if [[ $route == cec ]]; then
        error=$(cec_transmit "$target" --user-control-released) || unusable "$error"
    fi
    now
    last=$held
    last_at=$current
    held=""
}

retrying() {
    [[ $route != cec && -z $refused && $retry -gt 0 ]]
}

handle() {
    now
    case $1 in
        press)
            if [[ $2 == "$held" ]]; then
                alive_until=$((current + keepalive))
                return
            fi
            [[ $2 != "$last" ]] || ((current - last_at >= guard)) || return
            [[ -z $held ]] || release
            [[ -n ${ui[$2]:-} ]] || return
            if retrying && ((SECONDS - probed >= retry)); then
                probe
            fi
            held=$2
            press "$2"
            alive_until=$((current + keepalive))
            repeat_at=0
            [[ $2 == mute ]] || repeat_at=$((current + repeat))
            ;;
        release)
            [[ $2 != "$held" ]] || release
            ;;
        refused)
            if [[ $route == cec ]]; then
                refused=1
                unusable "logical address $target refused the volume keys (Feature Abort)"
            fi
            ;;
        power)
            cec-ctl -s -d "$followed" -t "$2" --report-power-status pwr-state=on >/dev/null 2>&1
            ;;
    esac
}

tick() {
    now
    if ((current >= alive_until)); then
        release
    elif ((repeat_at > 0 && current >= repeat_at)); then
        press "$held"
        repeat_at=$((current + repeat))
    fi
}

rm -f "$fifo"
mkfifo -m 600 "$fifo"
exec 3<>"$fifo"
probe

while :; do
    wait_us=""
    if [[ -n $held ]]; then
        now
        deadline=$alive_until
        ((repeat_at == 0 || repeat_at >= deadline)) || deadline=$repeat_at
        wait_us=$((deadline - current))
    elif retrying; then
        wait_us=$(((retry - (SECONDS - probed)) * 1000000))
    fi
    timeout=()
    if [[ -n $wait_us ]]; then
        if ((wait_us <= 0)); then
            if [[ -n $held ]]; then tick; else probe; fi
            continue
        fi
        timeout=(-t "$(seconds "$wait_us")")
    fi
    if read -r -u 3 "${timeout[@]}" command key; then
        handle "$command" "${key:-}"
    elif [[ -n $held ]]; then
        tick
    else
        probe
    fi
done
