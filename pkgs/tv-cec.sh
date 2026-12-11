# CEC helpers shared by tv-volume and tv-power (cec-ctl). Both use the same
# adapter: $device, or the first one with a valid physical address, set up as
# a playback device by whichever daemon comes first.

cec_adapter() {
    local candidate address
    if [[ -n $device ]]; then
        echo "$device"
        return
    fi
    for candidate in /dev/cec[0-9]*; do
        [[ -e $candidate ]] || continue
        address=$(cec-ctl -s -d "$candidate" -x 2>/dev/null) || continue
        if [[ $address != f.f.f.f && $address != 0.0.0.0 ]]; then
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
