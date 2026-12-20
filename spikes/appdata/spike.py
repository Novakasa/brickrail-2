"""Host side of the AppData spike: downloads hub.py and runs its phases.

    uv run python spike.py [phase ...]
"""
import asyncio
import statistics
import subprocess
import struct
import sys
import time
from pathlib import Path

from bleak import BleakClient, BleakScanner
from pybricksdev.compile import compile_multi_file

SERVICE = "c5f50001-8280-46da-89f4-6d8051e4aeef"
COMMAND_EVENT = "c5f50002-8280-46da-89f4-6d8051e4aeef"
CAPABILITIES = "c5f50003-8280-46da-89f4-6d8051e4aeef"

CMD_STOP, CMD_START, CMD_META, CMD_RAM, CMD_APP_DATA = 0, 1, 3, 4, 7
EV_STATUS, EV_STDOUT, EV_APP_DATA = 0, 1, 2
RUNNING = 1 << 6

PATTERN_OFFSET, PATTERN = 2, 152
TAIL_OFFSET, TAIL = 154, 148


class Hub:
    def __init__(self):
        self.client = None
        self.address = None
        self.app = asyncio.Queue()
        self.running = False
        self.stdout = b""
        self.other = {}

    def on_event(self, _, data):
        now = time.perf_counter()
        kind, body = data[0], bytes(data[1:])
        if kind == EV_STATUS:
            self.running = bool(struct.unpack_from("<I", body)[0] & RUNNING)
        elif kind == EV_STDOUT:
            self.stdout += body
            *lines, self.stdout = self.stdout.split(b"\n")
            for line in lines:
                print("    hub>", line.decode(errors="replace").rstrip())
        elif kind == EV_APP_DATA:
            self.app.put_nowait((now, body))
        else:
            self.other[kind] = self.other.get(kind, 0) + 1

    async def connect(self):
        if self.address is None:
            found = await BleakScanner.discover(timeout=6, return_adv=True)
            hubs = [d for d, adv in found.values() if SERVICE in adv.service_uuids]
            if not hubs:
                sys.exit("no Pybricks hub advertising")
            device = hubs[0]
            self.address = device.address
        else:
            device = await BleakScanner.find_device_by_address(self.address, timeout=15)
            if device is None:
                return False
        self.client = BleakClient(device)
        await self.client.connect()
        await self.client.start_notify(COMMAND_EVENT, self.on_event)
        return True

    async def command(self, data):
        await self.client.write_gatt_char(COMMAND_EVENT, data, response=True)

    async def write(self, offset, data):
        await self.command(struct.pack("<BH", CMD_APP_DATA, offset) + data)

    async def set_phase(self, p):
        await self.write(0, bytes([p]))

    async def download_and_start(self, path):
        caps = await self.client.read_gatt_char(CAPABILITIES)
        max_write = struct.unpack_from("<H", caps)[0]
        program = await compile_multi_file(str(path), 6)
        print(f"program {len(program)} bytes, max write {max_write}")
        await self.command(bytes([CMD_STOP]))
        await asyncio.sleep(0.5)
        await self.command(struct.pack("<BI", CMD_META, 0))
        step = max_write - 5
        for i in range(0, len(program), step):
            await self.command(struct.pack("<BI", CMD_RAM, i) + program[i : i + step])
        await self.command(struct.pack("<BI", CMD_META, len(program)))
        await self.command(bytes([CMD_START]))

    async def next(self, timeout=10.0):
        return await asyncio.wait_for(self.app.get(), timeout)

    async def until_report(self, p, timeout=30.0):
        """Collects messages until the report of phase p; returns both."""
        seen = []
        deadline = time.perf_counter() + timeout
        while True:
            t, body = await self.next(deadline - time.perf_counter())
            if body[0] == 0x80 | p:
                return seen, body[1:]
            seen.append((t, body))

    def drain(self):
        while not self.app.empty():
            self.app.get_nowait()


async def atomic(hub, p):
    """p=1: the pattern in one write. p=2: the same in two, as a control."""
    await hub.write(PATTERN_OFFSET, bytes(PATTERN))
    await hub.set_phase(p)
    writes = 0
    k = 0
    end = time.perf_counter() + 15
    start = time.perf_counter()
    while time.perf_counter() < end:
        k = (k + 1) % 256
        data = bytes([k]) * PATTERN
        if p == 1:
            await hub.write(PATTERN_OFFSET, data)
        else:
            half = PATTERN // 2
            await hub.write(PATTERN_OFFSET, data[:half])
            await hub.write(PATTERN_OFFSET + half, data[half:])
        writes += 1
    elapsed = time.perf_counter() - start
    await hub.set_phase(0)
    _, body = await hub.until_report(p)
    reads, bad, changes = struct.unpack("<III", body)
    label = "one write" if p == 1 else "two writes (control)"
    print(
        f"[{p}] atomic, {label}: host wrote {writes} patterns in {elapsed:.1f} s "
        f"({elapsed / writes * 1000:.1f} ms each); hub read {reads} times, "
        f"saw {changes} changes, {bad} torn"
    )


async def echo(hub, p):
    await hub.set_phase(p)
    await asyncio.sleep(0.3)
    hub.drain()
    times = []
    acks = []
    for i in range(1, 101):
        t0 = time.perf_counter()
        await hub.write(1, bytes([i]))
        t1 = time.perf_counter()
        while True:
            t, body = await hub.next()
            if body == bytes([p, i]):
                break
        times.append((t - t0) * 1000)
        acks.append((t1 - t0) * 1000)
    await hub.set_phase(0)
    await hub.until_report(p)

    def stats(v):
        v = sorted(v)
        return f"min {v[0]:.0f}, median {statistics.median(v):.0f}, p95 {v[94]:.0f}, max {v[-1]:.0f} ms"

    print(f"[{p}] round trip, write to echo:  {stats(times)}")
    print(f"[{p}] write acknowledged after:   {stats(acks)}")
    print(f"[{p}] echo before the write's ack: {sum(t < a for t, a in zip(times, acks))} of 100")


async def flood(hub, p):
    await hub.set_phase(p)
    seen, body = await hub.until_report(p)
    n, ms = struct.unpack("<HI", body)
    got = [struct.unpack("<BH", b)[1] for _, b in seen if b[0] == p]
    print(
        f"[{p}] blocking flood: hub sent {n} in {ms} ms ({ms / n:.1f} ms per write); "
        f"host got {len(got)}, in order: {got == sorted(got)}, missing {n - len(set(got))}"
    )
    await hub.set_phase(0)


async def flood_async(hub, p):
    await hub.set_phase(p)
    seen, body = await hub.until_report(p)
    ms, spins, errors = struct.unpack("<III", body)
    got = [struct.unpack("<BBH", b)[1:] for _, b in seen if b[0] == p]
    per_tag = {tag: [i for t, i in got if t == tag] for tag in (0, 1)}
    print(
        f"[{p}] async flood, two tasks of 100 writes: {ms} ms, {errors} errors, "
        f"{spins} passes of a third task meanwhile ({ms / max(spins, 1):.2f} ms per pass)"
    )
    for tag, values in per_tag.items():
        print(f"      task {tag}: host got {len(values)}, in order: {values == sorted(values)}")
    await hub.set_phase(0)


async def sizes(hub, p):
    await hub.set_phase(p)
    seen, body = await hub.until_report(p)
    longest = max((len(b) for _, b in seen if b[0] == p), default=0)
    print(f"[{p}] event size: hub accepted up to {body[0]} bytes, host received up to {longest}")
    await hub.set_phase(0)


async def tail(hub, p):
    data = bytes((i * 7 + 3) % 256 for i in range(TAIL))
    await hub.write(TAIL_OFFSET, data)
    await hub.set_phase(p)
    _, body = await hub.until_report(p)
    print(f"[{p}] write at offset {TAIL_OFFSET}: sum on hub {struct.unpack('<I', body)[0]}, expected {sum(data)}")
    for offset, size in ((TAIL_OFFSET + TAIL - 1, 2), (0, 153)):
        try:
            await hub.write(offset, bytes(size))
            print(f"      write of {size} at {offset}: accepted")
        except Exception as e:
            print(f"      write of {size} at {offset}: {e}")
    await hub.set_phase(0)


async def gone_until(hub, p):
    """Sets phase p, disconnects, and times the hub's next advertisement."""
    await hub.set_phase(p)
    t0 = time.perf_counter()
    await hub.client.disconnect()
    t_disc = time.perf_counter() - t0
    device = await BleakScanner.find_device_by_address(hub.address, timeout=40)
    seen = time.perf_counter() - t0
    if device is None:
        print(f"[{p}] hub not seen for 40 s")
        return None
    await asyncio.sleep(1)
    await hub.connect()
    await asyncio.sleep(1)
    print(
        f"[{p}] disconnected {t_disc:.1f} s into the phase, hub advertised again at "
        f"{seen:.1f} s; program running after reconnect: {hub.running}"
    )
    return seen


async def offline(hub, p):
    if await gone_until(hub, p) is not None:
        print("      the program ends itself at 20 s")
    return False


async def recreate(hub, p):
    if await gone_until(hub, p) is not None:
        print("      the program ends itself at 8 s if creating AppData failed, at 16 s if it worked")
    return False


async def watchdog(hub, p):
    if await gone_until(hub, p) is not None:
        print("      the program ends itself when a status write fails")
    return False


async def unclean(hub, p):
    """Switches the adapter off under a running program."""
    await hub.set_phase(p)
    await asyncio.sleep(3)
    last = None
    while not hub.app.empty():
        t, body = hub.app.get_nowait()
        if body[0] == p:
            last = (t, struct.unpack("<BHI", body)[2])
    subprocess.run(["bluetoothctl", "power", "off"], capture_output=True)
    t_off = time.perf_counter()
    off_hub_ms = last[1] + (t_off - last[0]) * 1000
    await asyncio.sleep(2)
    subprocess.run(["bluetoothctl", "power", "on"], capture_output=True)
    await asyncio.sleep(2)
    device = await BleakScanner.find_device_by_address(hub.address, timeout=40)
    seen = time.perf_counter() - t_off
    if device is None:
        print(f"[{p}] hub not seen for 40 s after the adapter came back")
        return False
    await asyncio.sleep(1)
    hub.drain()
    await hub.connect()
    await hub.command(bytes([CMD_START]))
    _, hello = await hub.next()
    await asyncio.sleep(0.5)
    await hub.set_phase(12)
    _, body = await hub.until_report(12)
    t_start, t_raise, longest, n = struct.unpack("<IIIH", body)
    print(
        f"[{p}] adapter off at {off_hub_ms:.0f} ms on the hub's clock; the failing write "
        f"started at {t_start} ms and raised at {t_raise} ms, {t_raise - off_hub_ms:.0f} ms after the loss"
    )
    print(
        f"      {n} statuses sent before it, the slowest took {longest} ms; "
        f"hub seen again {seen:.1f} s after the loss (scan started 4 s after it)"
    )
    print(f"      program restarted without a download, first event {hello.hex()}")
    await hub.set_phase(0)
    return False


async def lost(hub, p):
    """The link is lost for real: someone carries the hub out of range.

    Runs the hub's phase 11 and waits for the connection to die.
    """
    await hub.set_phase(11)
    print(f"[{p}] statuses running: take the hub out of range now, bring it back once this says so")
    last = None
    deadline = time.perf_counter() + 180
    while hub.client.is_connected and time.perf_counter() < deadline:
        while not hub.app.empty():
            t, body = hub.app.get_nowait()
            if body[0] == 11:
                last = (t, *struct.unpack("<BHI", body)[1:])
        await asyncio.sleep(0.05)
    if hub.client.is_connected:
        print(f"[{p}] still connected after 180 s")
        return
    t_gone = time.perf_counter()
    print(
        f"      host lost the connection {t_gone - last[0]:.1f} s after the last status, "
        f"number {last[1]}, sent at {last[2]} ms on the hub's clock; bring the hub back"
    )
    device = await BleakScanner.find_device_by_address(hub.address, timeout=180)
    if device is None:
        print(f"[{p}] hub not seen for 180 s")
        return False
    print(f"      hub seen again {time.perf_counter() - last[0]:.1f} s after the last status")
    await asyncio.sleep(1)
    hub.drain()
    await hub.connect()
    await hub.command(bytes([CMD_START]))
    await hub.next()
    await asyncio.sleep(0.5)
    await hub.set_phase(12)
    _, body = await hub.until_report(12)
    t_start, t_raise, longest, n = struct.unpack("<IIIH", body)
    _, last_n, last_ms = last
    print(f"      last status the host got: number {last_n}, sent at {last_ms} ms on the hub's clock")
    print(
        f"      the hub counted {n} sent, so {n - last_n - 1} it believed sent never arrived; "
        f"the slowest of them took {longest} ms"
    )
    print(
        f"      the failing write started at {t_start} ms and raised at {t_raise} ms: "
        f"blocked {t_raise - t_start} ms, {t_raise - last_ms} ms after the last delivered status"
    )
    await hub.set_phase(0)
    return False


async def stored(hub, p):
    """Reads back what the hub's phase 11 left in storage."""
    await hub.set_phase(p)
    _, body = await hub.until_report(p)
    t_start, t_raise, longest, n = struct.unpack("<IIIH", body)
    print(
        f"[{p}] stored by the last run: {n} statuses sent, the slowest took {longest} ms; "
        f"the failing write started at {t_start} ms and raised at {t_raise} ms (blocked {t_raise - t_start} ms)"
    )
    await hub.set_phase(0)


async def heartbeat(hub, p):
    """Out of range again, with the hub watching a heartbeat from the host."""
    await hub.set_phase(p)
    print(f"[{p}] heartbeat running: take the hub out of range now")
    last = None
    beat = 0
    deadline = time.perf_counter() + 180
    while hub.client.is_connected and time.perf_counter() < deadline:
        beat = (beat + 1) % 256
        try:
            await asyncio.wait_for(hub.write(1, bytes([beat])), 2)
        except Exception:
            pass
        while not hub.app.empty():
            t, body = hub.app.get_nowait()
            if body[0] == p:
                last = (t, *struct.unpack("<BHI", body)[1:])
        await asyncio.sleep(0.2)
    if hub.client.is_connected:
        print(f"[{p}] still connected after 180 s")
        return
    print(
        f"      host lost the connection {time.perf_counter() - last[0]:.1f} s after the last status, "
        f"number {last[1]}, sent at {last[2]} ms on the hub's clock; bring the hub back"
    )
    body = None
    for attempt in range(1, 6):
        try:
            device = await BleakScanner.find_device_by_address(hub.address, timeout=60)
            if device is None:
                continue
            await asyncio.sleep(2)
            hub.drain()
            await hub.connect()
            await hub.command(bytes([CMD_START]))
            await hub.next()
            await asyncio.sleep(0.5)
            await hub.set_phase(12)
            _, body = await hub.until_report(12, 10)
            break
        except Exception as e:
            print(f"      attempt {attempt} to get back in: {e!r}")
    if body is None:
        return False
    seen, ended, gap, n = struct.unpack("<IIIH", body)
    print(
        f"      hub: heartbeat last changed at {seen} ms, program ended at {ended} ms, "
        f"{ended - last[2]} ms after the last delivered status"
    )
    print(f"      hub: {n} statuses sent; the watcher was never held up longer than {gap} ms")
    await hub.set_phase(0)
    return False


PHASES = {1: atomic, 2: atomic, 3: echo, 4: flood, 5: flood_async, 6: sizes, 7: tail, 8: offline, 9: recreate, 10: watchdog, 11: unclean, 12: stored, 13: lost, 14: heartbeat}


async def main():
    wanted = [int(a) for a in sys.argv[1:]] or list(PHASES)
    hub = Hub()
    await hub.connect()
    print("connected to", hub.address)
    try:
        await hub.download_and_start(Path(__file__).parent / "hub.py")
        _, hello = await hub.next()
        print("first AppData event from the hub:", hello.hex())
        await asyncio.sleep(0.5)
        for p in wanted:
            try:
                if await PHASES[p](hub, p) is False:
                    break
            except asyncio.TimeoutError:
                print(f"[{p}] timed out; program running: {hub.running}")
                break
            await asyncio.sleep(0.3)
    finally:
        try:
            await hub.command(bytes([CMD_STOP]))
            await asyncio.sleep(0.3)
            await hub.client.disconnect()
        except Exception as e:
            print("cleanup:", repr(e))


asyncio.run(main())
