# tv-power: standby, wake, restart and shut down. `tv-power daemon` (the user
# unit tv-power) owns the state; every other command is one line on its FIFO.
#
# Standby: the launcher comes back (tv-home, so the app on screen is frozen
# like on Home), sway switches to the mode $mode, in which every remote key
# only wakes, the outputs power off, the TV gets <Standby> over CEC and the
# CPU governor unit starts; with $suspendAfter set the box suspends to RAM
# after that long in standby. Wake (also when the box resumes from suspend)
# undoes it and turns the TV on (<Image View On>, <Active Source>). With CEC
# the daemon follows the bus: a <Standby> from the TV puts the box to standby, a route to our physical
# address (<Set Stream Path>, <Routing Change>, <Routing Information>) wakes
# it, and it answers <Give Device Power Status> with its real state. It
# claims <Active Source> at start, on wake and when the TV routes to it, and
# answers <Request Active Source> while it has the input and <Menu Request>
# with "activated". With $keys set the TV remote's <User Control Pressed> and
# <User Control Released> go to that command (tv-cec-keys), which types them
# as the USB remote. It follows changes of the physical address (another
# HDMI input).

state=on
dev=""
physical=""
monitor=""
generation=0
probed=0
warned=""
# Standby began at $SECONDS = standbyAt; the box suspended since (with
# $suspendAfter set: seconds in standby before it does).
standbyAt=0
suspended=0
# We sent <Active Source> and nobody took over since; once claimed at start.
active=0
claimed=0

log() {
    echo "$*" >&2
}

unavailable() {
    [[ $warned == "$1" ]] || log "CEC power control unavailable ($1)"
    warned=$1
    dev=""
}

follow() {
    generation=$((generation + 1))
    [[ -z $monitor ]] || kill "$monitor" 2>/dev/null
    cec-ctl -s -d "$dev" -W 2>/dev/null > >(awk -v me="$physical" -v gen="$generation" -v keys="$keys" '
        function key(line) { if (keys != "") { print line | keys; fflush(keys) } }
        function tell(line) { print line; fflush() }
        /^Received from / {
            want = ""
            match($0, /\(([0-9]+) to/, from)
            if (/: STANDBY /) tell("tv-off")
            else if (/: GIVE_DEVICE_POWER_STATUS /) tell("status " from[1])
            else if (/: MENU_REQUEST /) tell("menu-request " from[1])
            else if (/: REQUEST_ACTIVE_SOURCE /) tell("request-active")
            else if (/: USER_CONTROL_PRESSED /) want = "ui-cmd:"
            else if (/: USER_CONTROL_RELEASED /) key("release")
            else if (/: (SET_STREAM_PATH|ROUTING_INFORMATION) /) { want = "phys-addr:"; kind = "route" }
            else if (/: ROUTING_CHANGE /) { want = "new-phys-addr:"; kind = "route" }
            else if (/: ACTIVE_SOURCE /) { want = "phys-addr:"; kind = "active" }
            next
        }
        # A new physical address (another HDMI input, set by the kernel or by
        # tv-cec-address); f.f.f.f while the screen is gone.
        /Event: State Change: PA: / {
            if (match($0, /PA: ([0-9a-f.]+),/, pa) && pa[1] != me) { me = pa[1]; tell("address " me) }
            next
        }
        want == "ui-cmd:" && $1 == want { if (match($0, /\(0x([0-9a-f]+)\)/, ui)) key("press " ui[1]); want = ""; next }
        want != "" && $1 == want {
            if ($2 == me) { if (kind == "route") tell("tv-on") }
            else tell("elsewhere")
            want = ""
        }
        END { tell("lost " gen) }
    ' >&3) &
    monitor=$!
}

probe() {
    probed=$SECONDS
    dev=$(cec_adapter) || {
        unavailable "no connected CEC adapter"
        return 1
    }
    cec_claim "$dev" "$osdName" >/dev/null || {
        unavailable "$dev has no logical address"
        return 1
    }
    physical=$(cec-ctl -s -d "$dev" -x 2>/dev/null)
    follow
    warned=""
    log "CEC power control on $dev (physical address $physical)"
    # At start, and again after the adapter came back if we had the input.
    if [[ $state == on ]] && ((!claimed || active)); then
        claimed=1
        claim
    fi
}

# <Active Source>: the TV shows our input (and may now pass its remote's
# keys to us).
claim() {
    send 15 --active-source "phys-addr=$physical"
    active=1
}

# CEC is on and the adapter usable (probed now if it was not).
ready() {
    ((cec)) || return 1
    [[ -n $dev ]] || probe
}

send() {
    local error
    error=$(cec_transmit "$@") || log "CEC ${*:2} to $1 failed: $error"
}

# The real outputs by name (not the backstage HEADLESS-*), so `*` is never
# stored as an output config.
# Sway may drop a change while the previous one is still being applied (a
# quick wake after standby), so the state is checked and the change repeated.
outputs() {
    local name names want=true attempt
    [[ $1 == on ]] || want=false
    for attempt in 1 2 3 4 5; do
        names=$(timeout 5 swaymsg -r -t get_outputs | jq -r --argjson want "$want" '.[] | select((.name | startswith("HEADLESS-") | not) and .power != $want) | .name') || {
            log "sway: cannot list the outputs"
            return
        }
        [[ -n $names ]] || return 0
        ((attempt == 1)) || log "sway: output power $1 again ($names)"
        for name in $names; do
            timeout 5 swaymsg -q "output $name power $1" || log "sway: output $name power $1 failed"
        done
        sleep 0.5
    done
}

governor() {
    [[ -z $cpuUnit ]] || timeout 5 systemctl "$1" --no-block --no-ask-password "$cpuUnit" || log "systemctl $1 $cpuUnit failed"
}

# $1: why; $2: 1 to turn the TV off as well.
standby() {
    [[ $state == on ]] || return 0
    state=standby
    log "standby: $1"
    standbyAt=$SECONDS
    suspended=0
    tv-home >/dev/null 2>&1 || log "tv-home failed"
    timeout 5 swaymsg -q "mode $mode" || log "sway: mode $mode failed"
    outputs off
    if (($2)) && ready; then
        send 0 --standby
    fi
    governor start
}

# $1: why; $2: 1 to turn the TV on as well.
wake() {
    [[ $state == standby ]] || return 0
    state=on
    log "wake: $1"
    governor stop
    outputs on
    timeout 5 swaymsg -q "mode default" || log "sway: mode default failed"
    if ready; then
        if (($2)); then
            send 0 --image-view-on
        fi
        claim
    fi
}

# Suspend to RAM after $suspendAfter seconds in standby; tv-resume.service
# sends `resumed` when the box wakes (the remote's key, a wake-up event).
suspend_box() {
    suspended=1
    log "suspend: $((suspendAfter / 60)) min in standby"
    systemctl suspend --no-ask-password || log "systemctl suspend failed"
}

halt() {
    local verb=reboot
    [[ $1 == shutdown ]] && verb=poweroff
    log "$1"
    if ((tvOffOnShutdown)) && ready; then
        send 0 --standby
    fi
    systemctl "$verb" --check-inhibitors=no || log "systemctl $verb failed"
}

handle() {
    case $1 in
        toggle)
            if [[ $state == on ]]; then
                standby "power key" 1
            else
                wake "power key" 1
            fi
            ;;
        standby) standby "requested" 1 ;;
        idle) standby "idle" 1 ;;
        wake) wake "key" 1 ;;
        # The box woke from suspend: a key of the remote (or another wake-up
        # source) woke it, so the TV comes on as well.
        resumed) wake "resumed from suspend" 1 ;;
        menu)
            wake "power menu" 1
            tv-home --power >/dev/null 2>&1 || log "tv-home --power failed"
            ;;
        restart | shutdown) halt "$1" ;;
        tv-off) ((!standbyOnTvOff)) || standby "the TV went to standby" 0 ;;
        tv-on)
            if [[ $state == on ]]; then
                [[ -z $dev ]] || claim
            elif ((wakeOnTvOn)); then
                wake "the TV switched to this input" 0
            fi
            ;;
        address)
            log "CEC physical address now $2"
            physical=$2
            ;;
        elsewhere) active=0 ;;
        request-active)
            if [[ $state == on && -n $dev ]] && ((active)); then
                claim
            fi
            ;;
        # Some TVs pass their remote's keys on only to a device whose menu
        # is "activated".
        menu-request) [[ -z $dev ]] || send "$2" --menu-status menu-state=activated ;;
        status)
            local power=on
            [[ $state == on ]] || power=standby
            [[ -z $dev ]] || send "$2" --report-power-status "pwr-state=$power"
            ;;
        lost)
            if [[ $2 == "$generation" && -n $dev ]]; then
                log "CEC monitor on $dev ended"
                dev=""
            fi
            ;;
        *) log "unknown request: $1" ;;
    esac
}

daemon() {
    rm -f "$fifo"
    mkfifo -m 600 "$fifo"
    exec 3<>"$fifo"
    # A restart in standby leaves nothing switched off.
    outputs on
    timeout 5 swaymsg -q "mode default" || true
    governor stop
    ((!cec)) || probe || true
    while :; do
        timeout=()
        wait_s=""
        if ((cec)) && [[ -z $dev ]]; then
            wait_s=$((retry - (SECONDS - probed)))
            if ((wait_s <= 0)); then
                probe || true
                continue
            fi
        fi
        if [[ -n $suspendAfter && $state == standby ]] && ((!suspended)); then
            local until_suspend=$((standbyAt + suspendAfter - SECONDS))
            if ((until_suspend <= 0)); then
                suspend_box
                continue
            fi
            if [[ -z $wait_s ]] || ((until_suspend < wait_s)); then
                wait_s=$until_suspend
            fi
        fi
        [[ -z $wait_s ]] || timeout=(-t "$wait_s")
        if read -r -u 3 "${timeout[@]}" command argument; then
            handle "$command" "${argument:-}"
        fi
    done
}

request() {
    [[ -p $fifo ]] && echo "$1" | dd of="$fifo" oflag=nonblock status=none 2>/dev/null
}

case ${1:-} in
    daemon) daemon ;;
    standby | wake | toggle | menu | idle | resumed)
        request "$1" || {
            log "tv-power: the daemon is not running"
            exit 1
        }
        ;;
    restart | shutdown)
        request "$1" || {
            log "tv-power: the daemon is not running, going ahead without it"
            cec=0
            halt "$1"
        }
        ;;
    *)
        log "usage: tv-power standby | wake | toggle | menu | resumed | restart | shutdown | daemon"
        exit 2
        ;;
esac
