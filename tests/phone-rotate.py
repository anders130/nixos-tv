"""Publish H.264 over RTSP/TCP the way ScreenStream's client mode does.

ScreenStream (dkrivoruchko/ScreenStream, streaming/rtsp) keeps one RTSP
session while the phone is turned: the encoder is prepared again at the new
size, and RtspClient's sending loop, on NewVideoParams, resets the H264
packetizer (a new random RTP sequence number) and picks a new random SSRC;
the new SPS/PPS go in band as a STAP-A before every IDR, and the encoder
makes a key frame every second (KEY_I_FRAME_INTERVAL 1). The RTP clock goes
on. This does the same with two prepared Annex B streams, one per
orientation, chosen by the content of a file ("portrait" / "landscape"); a
file "freeze" next to it holds the frames back without leaving the session.

usage: phone-rotate rtsp://user:pass@host:port/path portrait.h264 landscape.h264 state-dir [fps]
"""

import base64
import hashlib
import os
import random
import re
import socket
import struct
import sys
import threading
import time
import urllib.parse

FPS = int(sys.argv[5]) if len(sys.argv) > 5 else 25
MTU = 1000
PT = 96


def nals(data):
    for chunk in re.split(b"\x00\x00\x01", data):
        chunk = chunk.rstrip(b"\x00")
        if chunk:
            yield chunk


def access_units(path):
    """[(sps, pps, [[nal, ...] per frame])] from an Annex B file with AUDs."""
    with open(path, "rb") as file:
        data = file.read()
    sps = pps = None
    frames, frame = [], []
    for nal in nals(data):
        kind = nal[0] & 0x1F
        if kind == 9:
            if frame:
                frames.append(frame)
            frame = []
        elif kind == 7:
            sps = nal
        elif kind == 8:
            pps = nal
        elif kind in (1, 5):
            frame.append(nal)
    if frame:
        frames.append(frame)
    return sps, pps, frames


class Rtsp:
    def __init__(self, url):
        self.url = urllib.parse.urlsplit(url)
        self.base = f"rtsp://{self.url.hostname}:{self.url.port}{self.url.path}"
        self.sock = socket.create_connection((self.url.hostname, self.url.port))
        self.cseq = 0
        self.session = None
        self.auth = None
        self.lock = threading.Lock()

    def authorization(self, method, uri):
        user = urllib.parse.unquote(self.url.username or "")
        password = urllib.parse.unquote(self.url.password or "")
        kind, params = self.auth
        if kind == "basic":
            return "Basic " + base64.b64encode(f"{user}:{password}".encode()).decode()

        def md5(text):
            return hashlib.md5(text.encode()).hexdigest()
        ha1 = md5(f"{user}:{params['realm']}:{password}")
        response = md5(f"{ha1}:{params['nonce']}:{md5(f'{method}:{uri}')}")
        return f'Digest username="{user}", realm="{params["realm"]}", nonce="{params["nonce"]}", uri="{uri}", response="{response}"'

    def read_response(self):
        data = b""
        while b"\r\n\r\n" not in data:
            byte = self.sock.recv(1)
            if not byte:
                raise ConnectionError("server closed the connection")
            if not data and byte == b"$":
                header = self.sock.recv(3, socket.MSG_WAITALL)
                self.sock.recv(struct.unpack(">H", header[1:])[0], socket.MSG_WAITALL)
                continue
            data += byte
        head = data.decode()
        lines = head.split("\r\n")
        headers = {}
        for line in lines[1:]:
            if ":" in line:
                name, value = line.split(":", 1)
                headers.setdefault(name.strip().lower(), []).append(value.strip())
        length = int(headers.get("content-length", ["0"])[0])
        if length:
            self.sock.recv(length, socket.MSG_WAITALL)
        return int(lines[0].split()[1]), headers

    def request(self, method, uri, headers=None, body=""):
        for _ in range(2):
            self.cseq += 1
            lines = [f"{method} {uri} RTSP/1.0", f"CSeq: {self.cseq}", "User-Agent: phone-rotate"]
            if self.session:
                lines.append(f"Session: {self.session}")
            if self.auth:
                lines.append(f"Authorization: {self.authorization(method, uri)}")
            lines += [f"{name}: {value}" for name, value in (headers or {}).items()]
            if body:
                lines.append(f"Content-Length: {len(body)}")
            self.sock.sendall(("\r\n".join(lines) + "\r\n\r\n" + body).encode())
            status, reply = self.read_response()
            if status == 401 and self.auth is None:
                challenges = reply.get("www-authenticate", [])
                basic = next((c for c in challenges if c.lower().startswith("basic")), None)
                if basic is not None:
                    self.auth = ("basic", {})
                else:
                    params = dict(re.findall(r'(\w+)="([^"]*)"', challenges[0]))
                    self.auth = ("digest", params)
                continue
            if status != 200:
                raise RuntimeError(f"{method}: RTSP {status}")
            if "session" in reply:
                self.session = reply["session"][0].split(";")[0]
            return reply
        raise RuntimeError(f"{method}: not authorized")

    def interleaved(self, packet):
        with self.lock:
            self.sock.sendall(b"$\x00" + struct.pack(">H", len(packet)) + packet)

    def drain(self):
        # RTCP receiver reports from the server, on channel 1.
        while True:
            header = self.sock.recv(4, socket.MSG_WAITALL)
            if len(header) < 4:
                return
            self.sock.recv(struct.unpack(">H", header[2:])[0], socket.MSG_WAITALL)


class Packetizer:
    """RFC 6184 packetization mode 1, as ScreenStream's H264Packet does it."""

    def __init__(self):
        self.seq = random.randrange(0x10000)
        self.ssrc = random.getrandbits(32)

    def reset(self):
        # New random sequence, at least far enough away that a receiver sees a jump.
        self.seq = (self.seq + random.randrange(0x4000, 0xC000)) & 0xFFFF
        self.ssrc = random.getrandbits(32)

    def packet(self, payload, timestamp, marker):
        self.seq = (self.seq + 1) & 0xFFFF
        header = struct.pack(">BBHII", 0x80, (0x80 if marker else 0) | PT, self.seq, timestamp & 0xFFFFFFFF, self.ssrc)
        return header + payload

    def frame(self, sps, pps, frame, timestamp):
        payloads = []
        if any(nal[0] & 0x1F == 5 for nal in frame):
            nri = max(sps[0], pps[0]) & 0x60
            payloads.append(bytes([nri | 24]) + struct.pack(">H", len(sps)) + sps + struct.pack(">H", len(pps)) + pps)
        for nal in frame:
            if len(nal) <= MTU:
                payloads.append(nal)
                continue
            indicator = (nal[0] & 0xE0) | 28
            kind = nal[0] & 0x1F
            body = nal[1:]
            chunks = [body[i:i + MTU] for i in range(0, len(body), MTU)]
            for index, chunk in enumerate(chunks):
                fu = kind | (0x80 if index == 0 else 0) | (0x40 if index == len(chunks) - 1 else 0)
                payloads.append(bytes([indicator, fu]) + chunk)
        return [self.packet(p, timestamp, i == len(payloads) - 1) for i, p in enumerate(payloads)]


def orientation(path):
    try:
        with open(path, encoding="utf-8") as file:
            return file.read().strip() or "portrait"
    except OSError:
        return "portrait"


def main():
    url, portrait, landscape, state = sys.argv[1:5]
    streams = {"portrait": access_units(portrait), "landscape": access_units(landscape)}
    turned = os.path.join(state, "orientation")
    frozen = os.path.join(state, "freeze")
    current = orientation(turned)
    sps, pps, _ = streams[current]

    rtsp = Rtsp(url)
    profile = sps[1:4].hex()
    sprop = base64.b64encode(sps).decode() + "," + base64.b64encode(pps).decode()
    sdp = "\r\n".join([
        "v=0",
        f"o=- 0 0 IN IP4 {rtsp.url.hostname}",
        "s=ScreenStream",
        "c=IN IP4 0.0.0.0",
        "t=0 0",
        f"m=video 0 RTP/AVP {PT}",
        f"a=rtpmap:{PT} H264/90000",
        f"a=fmtp:{PT} packetization-mode=1;profile-level-id={profile};sprop-parameter-sets={sprop}",
        "a=control:trackID=0",
        "",
    ])
    rtsp.request("OPTIONS", rtsp.base)
    rtsp.request("ANNOUNCE", rtsp.base, {"Content-Type": "application/sdp"}, sdp)
    rtsp.request("SETUP", f"{rtsp.base}/trackID=0", {"Transport": "RTP/AVP/TCP;unicast;interleaved=0-1;mode=record"})
    rtsp.request("RECORD", rtsp.base, {"Range": "npt=0.000-"})
    threading.Thread(target=rtsp.drain, daemon=True).start()
    print(f"publishing {current}", flush=True)

    packetizer = Packetizer()
    clock = random.getrandbits(32)
    index = 0
    start = time.monotonic()
    count = 0
    while True:
        wanted = orientation(turned)
        if wanted != current:
            # The encoder is prepared again at the new size: a short gap, then
            # new parameter sets, sequence and SSRC, from a key frame.
            time.sleep(0.2)
            count = int((time.monotonic() - start) * FPS)
            current, index = wanted, 0
            packetizer.reset()
            print(f"turned to {current}", flush=True)
        sps, pps, frames = streams[current]
        count += 1
        timestamp = clock + count * (90000 // FPS)
        if not os.path.exists(frozen):
            for packet in packetizer.frame(sps, pps, frames[index], timestamp):
                rtsp.interleaved(packet)
        index = (index + 1) % len(frames)
        delay = start + count / FPS - time.monotonic()
        if delay > 0:
            time.sleep(delay)


if __name__ == "__main__":
    main()
