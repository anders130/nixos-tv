import asyncio
import sys

from async_upnp_client.aiohttp import AiohttpNotifyServer, AiohttpRequester
from async_upnp_client.client_factory import UpnpFactory
from async_upnp_client.profiles.dlna import DmrDevice, TransportState
from async_upnp_client.search import async_search

RENDERER = "urn:schemas-upnp-org:device:MediaRenderer:1"


async def discover(bind):
    found = {}

    async def on_response(headers):
        if headers.get("st") == RENDERER:
            found[headers["usn"]] = headers["location"]

    await async_search(async_callback=on_response, search_target=RENDERER, source=(bind, 0), timeout=4)
    return list(found.values())


async def wait(dmr, states, seconds=60):
    for _ in range(seconds * 2):
        await dmr.async_update(do_ping=False)
        if dmr.transport_state in states:
            return
        await asyncio.sleep(0.5)
    raise SystemExit(f"transport stayed {dmr.transport_state}, wanted {states}")


async def main(command, bind, *args):
    locations = await discover(bind)
    if not locations:
        raise SystemExit("no media renderer answered")
    requester = AiohttpRequester()
    device = await UpnpFactory(requester).async_create_device(locations[0])
    if command == "name":
        print(device.friendly_name)
        return
    notify = AiohttpNotifyServer(requester, source=(bind, 0))
    await notify.async_start_server()
    dmr = DmrDevice(device, notify.event_handler)
    await dmr.async_subscribe_services()
    await dmr.async_update()
    if command == "play":
        await dmr.async_set_transport_uri(args[0], "Test video")
        await dmr.async_wait_for_can_play(10)
        await dmr.async_play()
        await wait(dmr, [TransportState.PLAYING])
        await asyncio.sleep(3)
        await dmr.async_update(do_ping=False)
        await dmr.async_update(do_ping=False)
        print("position", dmr.media_position)
    elif command == "switch":
        await dmr.async_stop()
        await dmr.async_set_transport_uri(args[0], "Another video")
        await dmr.async_wait_for_can_play(10)
        await dmr.async_play()
        await wait(dmr, [TransportState.PLAYING])
    elif command == "pause":
        await dmr.async_pause()
        await wait(dmr, [TransportState.PAUSED_PLAYBACK])
    elif command == "stop":
        await dmr.async_stop()
        await wait(dmr, [TransportState.STOPPED])
    print(dmr.transport_state.name)
    await dmr.async_unsubscribe_services()
    await notify.async_stop_server()


if __name__ == "__main__":
    asyncio.run(main(*sys.argv[1:]))
