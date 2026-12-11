import json
import os
import signal
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.request

OVERLAY = 1


class Mpv:
    """One mpv process and its JSON IPC socket.

    Requests time out instead of failing: an mpv whose playloop is stuck
    (a hardware decoder that hangs on a resolution change) answers late or
    never, and the controller decides when to give up on it. Late replies
    are skipped by their request id.
    """

    def __init__(self, command, path, timeout):
        if os.path.exists(path):
            os.unlink(path)
        self.process = subprocess.Popen(command + [f"--input-ipc-server={path}"])
        self.timeout = timeout
        self.next_id = 0
        self.buffer = b""
        self.answered = time.monotonic()
        self.sock = None
        deadline = time.monotonic() + 30
        while self.sock is None and self.process.poll() is None:
            try:
                sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                sock.connect(path)
                self.sock = sock
            except OSError:
                sock.close()
                if time.monotonic() > deadline:
                    raise TimeoutError("mpv opened no IPC socket")
                time.sleep(0.1)
        self.answered = time.monotonic()

    def alive(self):
        return self.process.poll() is None

    def request(self, command):
        """mpv's reply, or None when it does not come within the timeout."""
        self.next_id += 1
        message = {"command": command, "request_id": self.next_id}
        self.sock.settimeout(self.timeout)
        try:
            self.sock.sendall((json.dumps(message) + "\n").encode())
        except socket.timeout:
            return None
        deadline = time.monotonic() + self.timeout
        while True:
            while b"\n" in self.buffer:
                line, self.buffer = self.buffer.split(b"\n", 1)
                try:
                    reply = json.loads(line)
                except ValueError:
                    continue
                if reply.get("request_id") == self.next_id:
                    self.answered = time.monotonic()
                    return reply
            left = deadline - time.monotonic()
            if left <= 0:
                return None
            self.sock.settimeout(left)
            try:
                data = self.sock.recv(65536)
            except socket.timeout:
                return None
            if not data:
                raise ConnectionError("mpv closed its socket")
            self.buffer += data

    def get(self, name):
        reply = self.request(["get_property", name])
        if reply is None:
            raise TimeoutError(name)
        return reply.get("data")

    def status(self):
        """The properties the controller watches, or None if mpv does not answer."""
        try:
            return {name: self.get(name) for name in ("idle-active", "pause", "time-pos", "video-params")}
        except TimeoutError:
            return None

    def overlay(self, text):
        self.request({
            "name": "osd-overlay",
            "id": OVERLAY,
            "format": "ass-events" if text else "none",
            "data": text or "",
            "res_x": 1920,
            "res_y": 1080,
        })

    def stop(self, grace):
        """Quit mpv: SIGTERM, and SIGKILL if it is still there after grace seconds."""
        if self.sock is not None:
            self.sock.close()
        if self.alive():
            self.process.terminate()
            try:
                self.process.wait(grace)
            except subprocess.TimeoutExpired:
                print(f"phone: mpv still running {grace} s after SIGTERM, killing it", flush=True)
                self.process.kill()
                self.process.wait()


def available(url):
    try:
        with urllib.request.urlopen(url, timeout=2) as response:
            return json.load(response).get("available", False)
    except (urllib.error.URLError, OSError, ValueError):
        return False


def ip(command, *args):
    result = subprocess.run([command, "-j", *args], capture_output=True, text=True)
    try:
        return json.loads(result.stdout or "[]")
    except ValueError:
        return []


def address(command):
    route = ip(command, "-4", "route", "get", "1.1.1.1")
    if route and route[0].get("prefsrc"):
        return route[0]["prefsrc"]
    for link in ip(command, "-4", "addr", "show", "scope", "global"):
        for info in link.get("addr_info", []):
            return info["local"]
    return "<tv-ip>"


def screen(config):
    url = config["advertised"].format(ip=address(config["ip"]))
    lines = [line.format(url=url) for line in config["lines"]]
    title = "{\\an5\\fs72\\b1}" + config["title"] + "{\\b0}\\N\\N"
    return title + "{\\fs44}" + "\\N".join(lines)


def windows(node, place=None):
    """(window, workspace name) for every window in a sway tree."""
    if node.get("type") == "workspace":
        place = node.get("name")
    if node.get("pid"):
        yield node, place
    for child in node.get("nodes", []) + node.get("floating_nodes", []):
        yield from windows(child, place)


def sway_tree(swaymsg):
    try:
        result = subprocess.run([swaymsg, "-t", "get_tree"], capture_output=True, text=True, timeout=5)
        return json.loads(result.stdout)
    except (OSError, subprocess.TimeoutExpired, ValueError):
        return {}


def workspace(swaymsg, pid):
    """The workspace of the window of process pid, if sway shows one."""
    return next((place for window, place in windows(sway_tree(swaymsg)) if window["pid"] == pid), None)


def move(swaymsg, pid, place):
    """Put the window of a restarted mpv where the old one was.

    The launcher brings an app's window on screen when the app starts; a
    window that comes later lands out of sight, like any new window.
    """
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        window = next((window for window, _ in windows(sway_tree(swaymsg)) if window["pid"] == pid), None)
        if window is not None:
            command = f'[con_id={window["id"]}] move container to workspace "{place}"; workspace "{place}"'
            try:
                subprocess.run([swaymsg, command], capture_output=True, timeout=5)
            except (OSError, subprocess.TimeoutExpired):
                pass
            return
        time.sleep(0.2)
    print("phone: the restarted mpv opened no window", flush=True)


def size(params):
    if isinstance(params, dict) and params.get("w") and params.get("h"):
        return params["w"], params["h"]
    return None


class Controller:
    """Keeps the phone's stream on screen.

    The phone restarts its encoder whenever the picture changes size (it is
    turned): new SPS/PPS in band, a new RTP sequence and SSRC, in the same
    RTSP session. mpv's software decoder follows; a hardware decoder may
    stall or hang instead. So: a stream whose playback time stops moving is
    reloaded, and an mpv that stops answering is killed and started again.
    """

    def __init__(self, config):
        self.config = config
        self.path = os.path.join(os.environ["XDG_RUNTIME_DIR"], config["socket"])
        self.mpv = None

    def start(self):
        self.mpv = Mpv(self.config["mpv"], self.path, self.config["timeout"])
        self.playing = None
        self.progress = time.monotonic()
        self.position = None
        self.shape = None

    def load(self, why):
        print(f"phone: {why}", flush=True)
        self.mpv.overlay(None)
        self.mpv.request(["loadfile", self.config["stream"]])
        self.playing = time.monotonic()
        self.progress = self.playing
        self.position = None

    def watch(self, status):
        """While the stream plays: notice new sizes and a stream that stopped moving."""
        now = time.monotonic()
        shape = size(status["video-params"])
        if shape and shape != self.shape:
            print(f"phone: video {shape[0]}x{shape[1]}", flush=True)
            self.shape = shape
        if status["pause"] or status["time-pos"] != self.position:
            self.position = status["time-pos"]
            self.progress = now
            return
        limit = self.config["start"] if self.position is None else self.config["stall"]
        if now - self.progress > limit:
            self.load(f"no new frames for {limit} s, reloading the stream")

    def step(self):
        """One poll; returns mpv's exit status once it has quit by itself."""
        mpv = self.mpv
        if not mpv.alive():
            return mpv.process.returncode
        status = mpv.status()
        if status is None:
            silent = time.monotonic() - mpv.answered
            if silent > self.config["hang"]:
                print(f"phone: mpv has not answered for {silent:.0f} s, restarting it", flush=True)
                place = workspace(self.config["swaymsg"], mpv.process.pid)
                mpv.stop(self.config["grace"])
                self.start()
                if place:
                    move(self.config["swaymsg"], self.mpv.process.pid, place)
            return None
        if available(self.config["available"]):
            if status["idle-active"]:
                self.load("stream available, playing")
            else:
                self.watch(status)
        else:
            if status["idle-active"] is False:
                print("phone: stream gone", flush=True)
                mpv.request(["stop"])
                self.shape = None
            mpv.overlay(screen(self.config))
        return None

    def run(self):
        self.start()
        while True:
            try:
                code = self.step()
            except ConnectionError:
                # mpv went away mid-request (Back quits it): wait for its exit status.
                try:
                    self.mpv.process.wait(self.config["grace"])
                except subprocess.TimeoutExpired:
                    self.mpv.stop(self.config["grace"])
                code = self.mpv.process.returncode
            if code is not None:
                return code
            time.sleep(self.config["poll"])


def leave(_signum, _frame):
    # Stopped (Home): main's finally quits mpv before this process ends.
    raise SystemExit(0)


def main():
    with open(sys.argv[1], encoding="utf-8") as file:
        config = json.load(file)
    for signum in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT):
        signal.signal(signum, leave)
    controller = Controller(config)
    code = 1
    try:
        code = controller.run()
    except (OSError, ValueError) as error:
        print(f"phone: {error}", flush=True)
    finally:
        for signum in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT):
            signal.signal(signum, signal.SIG_IGN)
        if controller.mpv is not None:
            controller.mpv.stop(config["grace"])
    sys.exit(code)


if __name__ == "__main__":
    main()
