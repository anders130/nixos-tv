# CEC helpers shared by tv-volume and tv-power (cec-ctl). Both use the same
# adapter: $device, or the first one with a valid physical address, set up as
# a playback device by whichever daemon comes first.

# The EDID of the screen showing the picture: a connected, enabled DRM
# connector other than a laptop's own panel.
cec_edid() {
    local connector
    for connector in /sys/class/drm/card*-*; do
        case ${connector##*/} in
        *-eDP-* | *-LVDS-* | *-DSI-* | *-Writeback-*) continue ;;
        esac
        [[ $(cat "$connector/status" 2>/dev/null) == connected ]] || continue
        [[ $(cat "$connector/enabled" 2>/dev/null) == enabled ]] || continue
        # sysfs gives the file no size: read it.
        (($(wc -c <"$connector/edid" 2>/dev/null || echo 0) > 0)) || continue
        echo "$connector/edid"
        return
    done
    return 1
}

# A valid physical address of adapter $1 (none: f.f.f.f, or 0.0.0.0, which
# only the TV itself has). An adapter that is not part of the graphics card
# (Pulse-Eight USB-CEC; capability "Physical Address") does not know it: it
# is set from the EDID of the screen showing the picture, if there is one
# (a TV that is off may hide it). Adapters of the graphics card (the Pi's
# HDMI, DisplayPort-to-HDMI adapters) get theirs from the kernel.
cec_address() {
    local address from error
    address=$(cec-ctl -s -d "$1" -x 2>/dev/null) || return 1
    if [[ $address == f.f.f.f ]] && from=$(cec_edid) &&
        grep -q '^[[:space:]]*Physical Address$' <<<"$(cec-ctl -d "$1" 2>/dev/null)"; then
        if error=$(cec-ctl -s -d "$1" --phys-addr-from-edid "$from" 2>&1 >/dev/null); then
            address=$(cec-ctl -s -d "$1" -x 2>/dev/null) || return 1
            echo "tv-cec: $1: physical address $address from $from" >&2
        else
            echo "tv-cec: $1: no physical address from $from: $error" >&2
        fi
    fi
    [[ $address != f.f.f.f && $address != 0.0.0.0 ]] && echo "$address"
}

cec_adapter() {
    local candidate address
    if [[ -n $device ]]; then
        cec_address "$device" >/dev/null || true
        echo "$device"
        return
    fi
    for candidate in /dev/cec[0-9]*; do
        [[ -e $candidate ]] || continue
        address=$(cec_address "$candidate") || continue
        if [[ -n $address ]]; then
            echo "$candidate"
            return
        fi
    done
    return 1
}

cec_logical() {
    local logical
    logical=$(cec-ctl -s -d "$1" -l 2>/dev/null)
    [[ $logical =~ ^[0-9]+$ && $logical != 15 ]] && echo "$logical"
}

# Prints the logical address of adapter $1, configuring it as a playback
# device named $2 first if it has none. Serialized with a lock, so two
# daemons starting together claim an address once (some TVs switch input on
# every claim). Fails with 2 when the adapter cannot be configured, 1 when
# it got no logical address.
cec_claim() {
    local logical lock status=0
    exec {lock}>"${XDG_RUNTIME_DIR:-/tmp}/tv-cec.lock"
    flock "$lock"
    logical=$(cec_logical "$1")
    if [[ -z $logical ]]; then
        if cec-ctl -s -d "$1" --playback -o "$2" >/dev/null 2>&1; then
            for _ in $(seq 30); do
                logical=$(cec_logical "$1")
                [[ -z $logical ]] || break
                sleep 0.1
            done
        else
            status=2
        fi
    fi
    exec {lock}>&-
    ((status == 0)) || return "$status"
    [[ -n $logical ]] || return 1
    echo "$logical"
}

# Sends one message from $dev to logical address $1 (the rest are cec-ctl
# arguments); prints why it failed.
cec_transmit() {
    local out
    out=$(cec-ctl -s -d "$dev" -t "$1" "${@:2}" 2>&1) || {
        echo "${out:-cec-ctl failed}"
        return 1
    }
    out=$(grep -o 'Tx, .*' <<<"$out" | head -n 1)
    [[ -z $out ]] || {
        echo "$out"
        return 1
    }
}
