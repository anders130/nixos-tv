import asyncio
import json
import logging
import os
import subprocess
import sys
import uuid
import xml.etree.ElementTree as ET

from async_upnp_client.const import DeviceInfo, ServiceInfo
from async_upnp_client.exceptions import UpnpActionError
from async_upnp_client.server import (
    UpnpServer,
    UpnpServerDevice,
    UpnpServerService,
    callable_action,
    create_event_var,
    create_state_var,
)

with open(sys.argv[1], encoding="utf-8") as config_file:
    CONFIG = json.load(config_file)

LOGGER = logging.getLogger("tv-cast")
OVERLAY = 1
TRANSITION_NOT_AVAILABLE = 701
NO_CONTENTS = 716
STATES = ["STOPPED", "PLAYING", "PAUSED_PLAYBACK", "TRANSITIONING", "NO_MEDIA_PRESENT"]
NOT_IMPLEMENTED = ["NOT_IMPLEMENTED"]


def clock(seconds):
    if seconds is None:
        return "NOT_IMPLEMENTED"
    seconds = max(0, int(seconds))
    return f"{seconds // 3600}:{seconds // 60 % 60:02}:{seconds % 60:02}"


def seconds(text):
    value = 0.0
    for part in text.split(":"):
        value = value * 60 + float(part)
    return value


def last_change(namespace, values):
    event = ET.Element("Event", xmlns=namespace)
    instance = ET.SubElement(event, "InstanceID", val="0")
    for name, value in values.items():
        attributes = {"val": str(value)}
        if name in ("Volume", "Mute"):
            attributes["channel"] = "Master"
        ET.SubElement(instance, name, attributes)
    return ET.tostring(event, encoding="unicode")


class Player:
    def __init__(self, path):
        self.path = path
        self.writer = None
        self.replies = {}
        self.request_id = 0
        self.connected = asyncio.Event()
        self.listeners = []

    async def watch(self):
        while True:
            try:
                reader, writer = await asyncio.open_unix_connection(self.path)
            except OSError:
                await asyncio.sleep(CONFIG["poll"])
                continue
            LOGGER.info("player connected")
            self.writer = writer
            reading = asyncio.create_task(self.read(reader))
            self.connected.set()
            try:
                await self.command("observe_property", 1, "pause")
                self.emit({"event": "connected"})
                await reading
            except (ConnectionError, OSError) as error:
                LOGGER.info("player: %s", error)
            finally:
                reading.cancel()
                self.connected.clear()
                self.writer = None
                for reply in self.replies.values():
                    reply.cancel()
                self.replies.clear()
                writer.close()
                LOGGER.info("player gone")
                self.emit({"event": "gone"})
            await asyncio.sleep(CONFIG["settle"])

    async def read(self, reader):
        while line := await reader.readline():
            message = json.loads(line)
            reply = self.replies.pop(message.get("request_id"), None)
            if reply is not None and not reply.done():
                reply.set_result(message)
            elif "event" in message:
                self.emit(message)

    def emit(self, message):
        for listener in self.listeners:
            listener(message)

    async def command(self, *args):
        if self.writer is None:
            return None
        self.request_id += 1
        reply = asyncio.get_running_loop().create_future()
        self.replies[self.request_id] = reply
        self.writer.write((json.dumps({"command": list(args), "request_id": self.request_id}) + "\n").encode())
        await self.writer.drain()
        try:
            return (await asyncio.wait_for(reply, CONFIG["reply"])).get("data")
        except (asyncio.TimeoutError, asyncio.CancelledError):
            return None

    async def overlay(self, text):
        if self.writer is None:
            return
        self.request_id += 1
        overlay = {
            "name": "osd-overlay",
            "id": OVERLAY,
            "format": "ass-events" if text else "none",
            "data": text or "",
            "res_x": 1920,
            "res_y": 1080,
        }
        self.writer.write((json.dumps({"command": overlay, "request_id": self.request_id}) + "\n").encode())
        await self.writer.drain()


class Transport:
    def __init__(self, player):
        self.player = player
        self.uri = ""
        self.metadata = ""
        self.loaded = None
        self.state = "NO_MEDIA_PRESENT"
        self.wanted = False
        self.launching = None
        self.closing = None
        self.volume = 100
        self.mute = False
        self.services = {}
        player.listeners.append(self.on_player)

    def changed(self):
        avt = self.services.get("AVT")
        if avt is not None:
            avt.state_variable("LastChange").value = last_change(
                "urn:schemas-upnp-org:metadata-1-0/AVT/",
                {
                    "TransportState": self.state,
                    "TransportStatus": "OK",
                    "AVTransportURI": self.uri,
                    "AVTransportURIMetaData": self.metadata,
                    "CurrentTrackURI": self.uri,
                    "CurrentTrackMetaData": self.metadata,
                    "NumberOfTracks": 1 if self.uri else 0,
                    "CurrentTransportActions": self.actions(),
                },
            )
        rc = self.services.get("RC")
        if rc is not None:
            rc.state_variable("LastChange").value = last_change(
                "urn:schemas-upnp-org:metadata-1-0/RCS/",
                {"Volume": self.volume, "Mute": int(self.mute)},
            )

    def actions(self):
        if self.state == "PLAYING":
            return "Pause,Stop,Seek"
        if self.state == "PAUSED_PLAYBACK":
            return "Play,Stop,Seek"
        if self.state == "TRANSITIONING":
            return "Stop"
        return "Play" if self.uri else ""

    def set_state(self, state):
        if state != self.state:
            LOGGER.info("transport: %s", state)
            self.state = state
            self.changed()

    def on_player(self, message):
        event = message.get("event")
        if event == "connected":
            asyncio.create_task(self.connected())
        elif event == "gone":
            self.keep_open()
            self.loaded = None
            self.wanted = False
            self.set_state("STOPPED" if self.uri else "NO_MEDIA_PRESENT")
        elif event == "file-loaded":
            asyncio.create_task(self.player.overlay(None))
            self.set_state("PLAYING")
        elif event == "end-file" and message.get("reason") in ("eof", "error"):
            self.loaded = None
            self.wanted = False
            self.set_state("STOPPED")
            self.close_later()
        elif event == "property-change" and message.get("name") == "pause" and self.loaded:
            self.set_state("PAUSED_PLAYBACK" if message.get("data") else "PLAYING")

    async def connected(self):
        await self.player.command("set_property", "volume", self.volume)
        await self.player.command("set_property", "mute", self.mute)
        if self.wanted and self.uri:
            await self.load()
        else:
            await self.player.overlay(waiting())

    def close_later(self):
        self.keep_open()
        self.closing = asyncio.create_task(self.close())

    def keep_open(self):
        if self.closing is not None:
            self.closing.cancel()
            self.closing = None

    async def close(self):
        await asyncio.sleep(CONFIG["linger"])
        if not self.wanted:
            await self.player.command("quit")

    async def load(self):
        LOGGER.info("playing %s", self.uri)
        self.keep_open()
        self.loaded = self.uri
        await self.player.command("loadfile", self.uri, "replace")
        await self.player.command("set_property", "pause", False)

    async def set_uri(self, uri, metadata):
        self.uri = uri
        self.metadata = metadata
        if self.loaded is not None and self.player.connected.is_set():
            await self.load()
        else:
            self.set_state("STOPPED")
        self.changed()

    async def play(self):
        if not self.uri:
            raise UpnpActionError(error_code=NO_CONTENTS, error_desc="No contents")
        self.wanted = True
        self.keep_open()
        if self.player.connected.is_set():
            if self.loaded != self.uri:
                await self.load()
            else:
                await self.player.command("set_property", "pause", False)
            return
        self.set_state("TRANSITIONING")
        if self.launching is None or self.launching.done():
            self.launching = asyncio.create_task(self.launch())

    async def launch(self):
        LOGGER.info("showing the cast tile")
        process = await asyncio.create_subprocess_exec(*CONFIG["launch"])
        await process.wait()
        try:
            await asyncio.wait_for(self.player.connected.wait(), CONFIG["start"])
        except asyncio.TimeoutError:
            LOGGER.warning("the cast tile did not come up")
            self.wanted = False
            self.set_state("STOPPED")

    async def stop(self):
        self.wanted = False
        self.loaded = None
        if self.player.connected.is_set():
            await self.player.command("stop")
            self.close_later()
        self.set_state("STOPPED" if self.uri else "NO_MEDIA_PRESENT")

    async def pause(self):
        if self.state not in ("PLAYING", "TRANSITIONING"):
            raise UpnpActionError(error_code=TRANSITION_NOT_AVAILABLE, error_desc="Transition not available")
        await self.player.command("set_property", "pause", True)

    async def seek(self, unit, target):
        if unit not in ("REL_TIME", "ABS_TIME"):
            raise UpnpActionError(error_code=TRANSITION_NOT_AVAILABLE, error_desc="Seek mode not supported")
        await self.player.command("seek", seconds(target), "absolute")

    async def position(self):
        if not self.player.connected.is_set():
            return None, None
        return await self.player.command("get_property", "time-pos"), await self.player.command("get_property", "duration")

    async def set_volume(self, volume):
        self.volume = volume
        await self.player.command("set_property", "volume", volume)
        self.changed()

    async def set_mute(self, mute):
        self.mute = mute
        await self.player.command("set_property", "mute", mute)
        self.changed()


def waiting():
    lines = [line.format(name=CONFIG["name"]) for line in CONFIG["lines"]]
    return "{\\an5\\fs72\\b1}" + CONFIG["title"] + "{\\b0}\\N\\N{\\fs44}" + "\\N".join(lines)


def service(name, kind, version=1):
    return ServiceInfo(
        service_id=f"urn:upnp-org:serviceId:{name}",
        service_type=f"urn:schemas-upnp-org:service:{name}:{version}",
        control_url=f"/upnp/control/{kind}",
        event_sub_url=f"/upnp/event/{kind}",
        scpd_url=f"/{kind}.xml",
        xml=ET.Element("server_service"),
    )


def string(**kwargs):
    return create_state_var("string", **kwargs)


INSTANCE = {"InstanceID": "A_ARG_TYPE_InstanceID"}
CHANNEL = {**INSTANCE, "Channel": "A_ARG_TYPE_Channel"}


class AVTransport(UpnpServerService):
    SERVICE_DEFINITION = service("AVTransport", "AVT")
    STATE_VARIABLE_DEFINITIONS = {
        "A_ARG_TYPE_InstanceID": create_state_var("ui4"),
        "LastChange": create_event_var("string", default=""),
        "TransportState": string(allowed=STATES, default="NO_MEDIA_PRESENT"),
        "TransportStatus": string(allowed=["OK", "ERROR_OCCURRED"], default="OK"),
        "TransportPlaySpeed": string(allowed=["1"], default="1"),
        "PlaybackStorageMedium": string(default="NETWORK"),
        "RecordStorageMedium": string(default="NOT_IMPLEMENTED"),
        "PossiblePlaybackStorageMedia": string(default="NETWORK"),
        "PossibleRecordStorageMedia": string(default="NOT_IMPLEMENTED"),
        "PossibleRecordQualityModes": string(default="NOT_IMPLEMENTED"),
        "CurrentRecordQualityMode": string(default="NOT_IMPLEMENTED"),
        "RecordMediumWriteStatus": string(default="NOT_IMPLEMENTED"),
        "CurrentPlayMode": string(allowed=["NORMAL"], default="NORMAL"),
        "NumberOfTracks": create_state_var("ui4", default="0"),
        "CurrentTrack": create_state_var("ui4", default="0"),
        "CurrentTrackDuration": string(default="0:00:00"),
        "CurrentMediaDuration": string(default="0:00:00"),
        "CurrentTrackMetaData": string(default=""),
        "CurrentTrackURI": string(default=""),
        "AVTransportURI": string(default=""),
        "AVTransportURIMetaData": string(default=""),
        "NextAVTransportURI": string(default=""),
        "NextAVTransportURIMetaData": string(default=""),
        "RelativeTimePosition": string(default="0:00:00"),
        "AbsoluteTimePosition": string(default="0:00:00"),
        "RelativeCounterPosition": create_state_var("i4", default="2147483647"),
        "AbsoluteCounterPosition": create_state_var("i4", default="2147483647"),
        "CurrentTransportActions": string(default=""),
        "A_ARG_TYPE_SeekMode": string(allowed=["TRACK_NR", "REL_TIME", "ABS_TIME"]),
        "A_ARG_TYPE_SeekTarget": string(),
    }

    @callable_action("SetAVTransportURI", {**INSTANCE, "CurrentURI": "AVTransportURI", "CurrentURIMetaData": "AVTransportURIMetaData"}, {})
    async def set_uri(self, InstanceID: int, CurrentURI: str, CurrentURIMetaData: str):
        await TRANSPORT.set_uri(CurrentURI, CurrentURIMetaData)
        return {}

    @callable_action("GetMediaInfo", INSTANCE, {
        "NrTracks": "NumberOfTracks",
        "MediaDuration": "CurrentMediaDuration",
        "CurrentURI": "AVTransportURI",
        "CurrentURIMetaData": "AVTransportURIMetaData",
        "NextURI": "NextAVTransportURI",
        "NextURIMetaData": "NextAVTransportURIMetaData",
        "PlayMedium": "PlaybackStorageMedium",
        "RecordMedium": "RecordStorageMedium",
        "WriteStatus": "RecordMediumWriteStatus",
    })
    async def media_info(self, InstanceID: int):
        _, duration = await TRANSPORT.position()
        return {
            "NrTracks": 1 if TRANSPORT.uri else 0,
            "MediaDuration": clock(duration) if duration else "0:00:00",
            "CurrentURI": TRANSPORT.uri,
            "CurrentURIMetaData": TRANSPORT.metadata,
            "NextURI": "",
            "NextURIMetaData": "",
            "PlayMedium": "NETWORK",
            "RecordMedium": "NOT_IMPLEMENTED",
            "WriteStatus": "NOT_IMPLEMENTED",
        }

    @callable_action("GetTransportInfo", INSTANCE, {
        "CurrentTransportState": "TransportState",
        "CurrentTransportStatus": "TransportStatus",
        "CurrentSpeed": "TransportPlaySpeed",
    })
    async def transport_info(self, InstanceID: int):
        return {"CurrentTransportState": TRANSPORT.state, "CurrentTransportStatus": "OK", "CurrentSpeed": "1"}

    @callable_action("GetPositionInfo", INSTANCE, {
        "Track": "CurrentTrack",
        "TrackDuration": "CurrentTrackDuration",
        "TrackMetaData": "CurrentTrackMetaData",
        "TrackURI": "CurrentTrackURI",
        "RelTime": "RelativeTimePosition",
        "AbsTime": "AbsoluteTimePosition",
        "RelCount": "RelativeCounterPosition",
        "AbsCount": "AbsoluteCounterPosition",
    })
    async def position_info(self, InstanceID: int):
        position, duration = await TRANSPORT.position()
        return {
            "Track": 1 if TRANSPORT.uri else 0,
            "TrackDuration": clock(duration) if duration else "0:00:00",
            "TrackMetaData": TRANSPORT.metadata,
            "TrackURI": TRANSPORT.uri,
            "RelTime": clock(position or 0),
            "AbsTime": clock(position or 0),
            "RelCount": 2147483647,
            "AbsCount": 2147483647,
        }

    @callable_action("GetDeviceCapabilities", INSTANCE, {
        "PlayMedia": "PossiblePlaybackStorageMedia",
        "RecMedia": "PossibleRecordStorageMedia",
        "RecQualityModes": "PossibleRecordQualityModes",
    })
    async def capabilities(self, InstanceID: int):
        return {"PlayMedia": "NETWORK", "RecMedia": "NOT_IMPLEMENTED", "RecQualityModes": "NOT_IMPLEMENTED"}

    @callable_action("GetTransportSettings", INSTANCE, {"PlayMode": "CurrentPlayMode", "RecQualityMode": "CurrentRecordQualityMode"})
    async def settings(self, InstanceID: int):
        return {"PlayMode": "NORMAL", "RecQualityMode": "NOT_IMPLEMENTED"}

    @callable_action("GetCurrentTransportActions", INSTANCE, {"Actions": "CurrentTransportActions"})
    async def current_actions(self, InstanceID: int):
        return {"Actions": TRANSPORT.actions()}

    @callable_action("Play", {**INSTANCE, "Speed": "TransportPlaySpeed"}, {})
    async def play(self, InstanceID: int, Speed: str):
        await TRANSPORT.play()
        return {}

    @callable_action("Pause", INSTANCE, {})
    async def pause(self, InstanceID: int):
        await TRANSPORT.pause()
        return {}

    @callable_action("Stop", INSTANCE, {})
    async def stop(self, InstanceID: int):
        await TRANSPORT.stop()
        return {}

    @callable_action("Seek", {**INSTANCE, "Unit": "A_ARG_TYPE_SeekMode", "Target": "A_ARG_TYPE_SeekTarget"}, {})
    async def seek(self, InstanceID: int, Unit: str, Target: str):
        await TRANSPORT.seek(Unit, Target)
        return {}

    @callable_action("Next", INSTANCE, {})
    async def next(self, InstanceID: int):
        raise UpnpActionError(error_code=TRANSITION_NOT_AVAILABLE, error_desc="Transition not available")

    @callable_action("Previous", INSTANCE, {})
    async def previous(self, InstanceID: int):
        raise UpnpActionError(error_code=TRANSITION_NOT_AVAILABLE, error_desc="Transition not available")


class RenderingControl(UpnpServerService):
    SERVICE_DEFINITION = service("RenderingControl", "RC")
    STATE_VARIABLE_DEFINITIONS = {
        "A_ARG_TYPE_InstanceID": create_state_var("ui4"),
        "A_ARG_TYPE_Channel": string(allowed=["Master"]),
        "LastChange": create_event_var("string", default=""),
        "Volume": create_state_var("ui2", allowed_range={"min": "0", "max": "100", "step": "1"}, default="100"),
        "Mute": create_state_var("boolean", default="0"),
        "PresetNameList": string(default="FactoryDefaults"),
        "A_ARG_TYPE_PresetName": string(allowed=["FactoryDefaults"]),
    }

    @callable_action("ListPresets", INSTANCE, {"CurrentPresetNameList": "PresetNameList"})
    async def presets(self, InstanceID: int):
        return {"CurrentPresetNameList": "FactoryDefaults"}

    @callable_action("SelectPreset", {**INSTANCE, "PresetName": "A_ARG_TYPE_PresetName"}, {})
    async def select_preset(self, InstanceID: int, PresetName: str):
        return {}

    @callable_action("GetVolume", CHANNEL, {"CurrentVolume": "Volume"})
    async def get_volume(self, InstanceID: int, Channel: str):
        return {"CurrentVolume": TRANSPORT.volume}

    @callable_action("SetVolume", {**CHANNEL, "DesiredVolume": "Volume"}, {})
    async def set_volume(self, InstanceID: int, Channel: str, DesiredVolume: int):
        await TRANSPORT.set_volume(DesiredVolume)
        return {}

    @callable_action("GetMute", CHANNEL, {"CurrentMute": "Mute"})
    async def get_mute(self, InstanceID: int, Channel: str):
        return {"CurrentMute": TRANSPORT.mute}

    @callable_action("SetMute", {**CHANNEL, "DesiredMute": "Mute"}, {})
    async def set_mute(self, InstanceID: int, Channel: str, DesiredMute: bool):
        await TRANSPORT.set_mute(DesiredMute)
        return {}


class ConnectionManager(UpnpServerService):
    SERVICE_DEFINITION = service("ConnectionManager", "CM")
    STATE_VARIABLE_DEFINITIONS = {
        "SourceProtocolInfo": create_event_var("string", default=""),
        "SinkProtocolInfo": create_event_var("string", default=",".join(CONFIG["sink"])),
        "CurrentConnectionIDs": create_event_var("string", default="0"),
        "A_ARG_TYPE_ConnectionStatus": string(allowed=["OK", "ContentFormatMismatch", "InsufficientBandwidth", "UnreliableChannel", "Unknown"]),
        "A_ARG_TYPE_ConnectionManager": string(),
        "A_ARG_TYPE_Direction": string(allowed=["Input", "Output"]),
        "A_ARG_TYPE_ProtocolInfo": string(),
        "A_ARG_TYPE_ConnectionID": create_state_var("i4"),
        "A_ARG_TYPE_AVTransportID": create_state_var("i4"),
        "A_ARG_TYPE_RcsID": create_state_var("i4"),
    }

    @callable_action("GetProtocolInfo", {}, {"Source": "SourceProtocolInfo", "Sink": "SinkProtocolInfo"})
    async def protocol_info(self):
        return {"Source": "", "Sink": ",".join(CONFIG["sink"])}

    @callable_action("GetCurrentConnectionIDs", {}, {"ConnectionIDs": "CurrentConnectionIDs"})
    async def connection_ids(self):
        return {"ConnectionIDs": "0"}

    @callable_action("GetCurrentConnectionInfo", {"ConnectionID": "A_ARG_TYPE_ConnectionID"}, {
        "RcsID": "A_ARG_TYPE_RcsID",
        "AVTransportID": "A_ARG_TYPE_AVTransportID",
        "ProtocolInfo": "A_ARG_TYPE_ProtocolInfo",
        "PeerConnectionManager": "A_ARG_TYPE_ConnectionManager",
        "PeerConnectionID": "A_ARG_TYPE_ConnectionID",
        "Direction": "A_ARG_TYPE_Direction",
        "Status": "A_ARG_TYPE_ConnectionStatus",
    })
    async def connection_info(self, ConnectionID: int):
        return {
            "RcsID": 0,
            "AVTransportID": 0,
            "ProtocolInfo": "",
            "PeerConnectionManager": "",
            "PeerConnectionID": -1,
            "Direction": "Input",
            "Status": "OK",
        }


def machine_id():
    try:
        with open("/etc/machine-id", encoding="utf-8") as file:
            return file.read().strip()
    except OSError:
        return "tv"


class Renderer(UpnpServerDevice):
    DEVICE_DEFINITION = DeviceInfo(
        device_type="urn:schemas-upnp-org:device:MediaRenderer:1",
        friendly_name=CONFIG["name"],
        manufacturer="nixos-tv",
        manufacturer_url=None,
        model_name="nixos-tv cast",
        model_url=None,
        udn=f"uuid:{uuid.uuid5(uuid.NAMESPACE_DNS, machine_id() + CONFIG['name'])}",
        upc=None,
        model_description="Plays what a phone casts, fullscreen on the TV",
        model_number="1",
        serial_number=machine_id(),
        presentation_url=None,
        url="/device.xml",
        icons=[],
        xml=ET.Element("server_device"),
    )
    EMBEDDED_DEVICES = []
    SERVICES = [AVTransport, RenderingControl, ConnectionManager]


def ip(*args):
    result = subprocess.run([CONFIG["ip"], "-j", *args], capture_output=True, text=True)
    try:
        return json.loads(result.stdout or "[]")
    except ValueError:
        return []


def address():
    if CONFIG["interface"]:
        links = ip("-4", "addr", "show", "dev", CONFIG["interface"])
    else:
        route = ip("-4", "route", "get", "1.1.1.1")
        if route and route[0].get("prefsrc"):
            return route[0]["prefsrc"]
        links = ip("-4", "addr", "show", "scope", "global")
    for link in links:
        for info in link.get("addr_info", []):
            if info.get("scope") == "global":
                return info["local"]
    return None


async def main():
    global TRANSPORT
    logging.basicConfig(level=logging.INFO, format="%(message)s")
    here = address()
    while here is None:
        LOGGER.info("waiting for a network address")
        await asyncio.sleep(CONFIG["start"])
        here = address()
    player = Player(os.path.join(os.environ["XDG_RUNTIME_DIR"], CONFIG["socket"]))
    TRANSPORT = Transport(player)
    server = UpnpServer(Renderer, (here, 0), http_port=CONFIG["port"])
    await server.async_start()
    device = server._device
    TRANSPORT.services = {
        "AVT": device.service("urn:schemas-upnp-org:service:AVTransport:1"),
        "RC": device.service("urn:schemas-upnp-org:service:RenderingControl:1"),
    }
    TRANSPORT.changed()
    LOGGER.info("renderer %s at %s%s", CONFIG["name"], server.base_uri, device.device_url)
    watching = asyncio.create_task(player.watch())
    while address() == here:
        await asyncio.sleep(CONFIG["recheck"])
    LOGGER.info("the network address changed, restarting")
    watching.cancel()
    await server.async_stop()
    sys.exit(1)


TRANSPORT = None

if __name__ == "__main__":
    asyncio.run(main())
