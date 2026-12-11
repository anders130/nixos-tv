def tv(vm, cmd):
    return vm.succeed(f"su tv -c 'XDG_RUNTIME_DIR={TV_RUNTIME} WAYLAND_DISPLAY=wayland-1 {cmd}'")


def kb(vm):
    return json.loads(tv(vm, "tv-keyboardd state"))


def wait_kb(vm, check, timeout=30):
    seen = {}

    def ok(_):
        seen["state"] = kb(vm)
        return check(seen["state"])

    try:
        retry(ok, timeout_seconds=timeout)
    except Exception:
        vm.log(f"last keyboard state: {json.dumps({k: v for k, v in seen.get('state', {}).items() if k != 'rows'})}")
        raise


def find(state, kind, label=None):
    for r, row in enumerate(state["rows"]):
        for c, key in enumerate(row["keys"]):
            if key["kind"] == kind and (label is None or key["label"] == label):
                return [r, c]
    return None


def go(vm, target):
    for _ in range(40):
        at = kb(vm)["focus"]
        if at == target:
            return
        if at[0] != target[0]:
            key = "up" if at[0] > target[0] else "down"
        else:
            key = "left" if at[1] > target[1] else "right"
        vm.send_key(key)
        wait_kb(vm, lambda s: s["focus"] != at, timeout=10)
    raise Exception(f"could not reach {target}")


def press(vm, kind, label=None):
    state = kb(vm)
    target = find(state, kind, label)
    if target is None:
        go(vm, find(state, "switch"))
        vm.send_key("ret")
        wait_kb(vm, lambda s: s["layer"] != state["layer"], timeout=10)
        target = find(kb(vm), kind, label)
    go(vm, target)
    vm.send_key("ret")


def type_text(vm, text):
    for ch in text:
        if ch == " ":
            press(vm, "space")
        elif ch == "\b":
            press(vm, "backspace")
        else:
            press(vm, "char", ch)
        vm.sleep(0.3)
