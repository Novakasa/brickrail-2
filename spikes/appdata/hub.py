# Hub side of the AppData spike. The host picks a phase by writing the
# control byte; every phase ends with a report whose first byte is
# 0x80 | phase.
#
# Buffer: mode 0 = [phase, arg], mode 1 = pattern (one host write),
# mode 2 = tail, only reachable by a write at a large offset.

from pybricks.hubs import CityHub
from pybricks.messaging import AppData
from pybricks.tools import StopWatch, multitask, run_task, wait
from ustruct import pack

PATTERN = 152
TAIL = 148
MODES = [(0, 2), (1, PATTERN), (2, TAIL)]

app = AppData(MODES)
sw = StopWatch()
hub = CityHub()


def phase():
    return app.get_bytes(0, 0)


def report(p, payload=b""):
    app.write_bytes(bytes([0x80 | p]) + payload)
    while phase() == p:
        wait(10)


def atomic(p):
    # Read the pattern as fast as possible; every byte of it must be equal.
    reads = bad = changes = 0
    last = -1
    while phase() == p:
        b = app.get_bytes(1)
        reads += 1
        if b != b[:1] * PATTERN:
            bad += 1
        if b[0] != last:
            last = b[0]
            changes += 1
    app.write_bytes(pack("<BIII", 0x80 | p, reads, bad, changes))


def echo(p):
    last = app.get_bytes(0, 1)
    while phase() == p:
        v = app.get_bytes(0, 1)
        if v != last:
            last = v
            app.write_bytes(pack("<BB", p, v))
    app.write_bytes(bytes([0x80 | p]))


def flood(p):
    n = 200
    sw.reset()
    for i in range(n):
        app.write_bytes(pack("<BH", p, i))
    report(p, pack("<HI", n, sw.time()))


def flood_async(p):
    state = [0, 0, 0]  # writers done, loop passes, errors

    async def writer(tag):
        for i in range(100):
            try:
                await app.write_bytes(pack("<BBH", p, tag, i))
            except Exception as e:
                state[2] += 1
                if state[2] == 1:
                    print("async write:", repr(e))
        state[0] += 1

    async def spinner():
        while state[0] < 2:
            state[1] += 1
            await wait(0)

    sw.reset()
    run_task(multitask(writer(0), writer(1), spinner()))
    report(p, pack("<III", sw.time(), state[1], state[2]))


def sizes(p):
    ok = 0
    for n in range(1, 64):
        try:
            app.write_bytes(bytes([p]) + bytes(n - 1))
            ok = n
        except Exception as e:
            print("size", n, repr(e))
            break
    report(p, pack("<B", ok))


def tail(p):
    report(p, pack("<I", sum(app.get_bytes(2))))


def offline(p):
    # The host drops the connection for good. The program ends itself 20 s
    # into the phase, so the moment the hub advertises again tells the host
    # whether the program outlived the connection.
    err = 0
    sw.reset()
    while sw.time() < 20000:
        try:
            app.write_bytes(pack("<BH", p, err))
        except Exception as e:
            err += 1
            if err == 1:
                print("offline write:", repr(e))
        wait(100)
    raise SystemExit


def recreate(p):
    # Can the object be created while no host is connected? The answer is
    # in when the program ends: 8 s into the phase for no, 16 s for yes.
    global app
    sw.reset()
    wait(4000)
    app.close()
    end = 16000
    try:
        app = AppData(MODES)
    except Exception as e:
        end = 8000
    while sw.time() < end:
        wait(100)
    raise SystemExit


def watchdog(p):
    # Ends the program on the first status that cannot be sent.
    n = 0
    while True:
        n += 1
        try:
            app.write_bytes(pack("<BH", p, n))
        except Exception:
            raise SystemExit
        wait(100)


def unclean(p):
    # The link dies without a goodbye. Statuses carry the hub's clock; what
    # the failing write looked like goes to storage, which outlives the
    # program, and phase 12 reads it back.
    n = longest = 0
    sw.reset()
    while True:
        t = sw.time()
        try:
            app.write_bytes(pack("<BHI", p, n, t))
        except Exception:
            hub.system.storage(0, write=pack("<IIIH", t, sw.time(), longest, n))
            raise SystemExit
        n += 1
        longest = max(longest, sw.time() - t)
        wait(100)


def stored(p):
    report(p, hub.system.storage(0, read=14))


def heartbeat(p):
    # Async: one task sends statuses, another watches a byte the host keeps
    # changing and ends the program when it has stood still for 1.5 s.
    st = [0, 0]  # statuses sent, longest gap between two passes of the watcher

    async def sender():
        while True:
            try:
                await app.write_bytes(pack("<BHI", p, st[0], sw.time()))
                st[0] += 1
            except Exception:
                pass
            await wait(100)

    async def watcher():
        last = app.get_bytes(0, 1)
        seen = prev = sw.time()
        while True:
            now = sw.time()
            st[1] = max(st[1], now - prev)
            prev = now
            v = app.get_bytes(0, 1)
            if v != last:
                last = v
                seen = now
            elif now - seen > 1500:
                hub.system.storage(0, write=pack("<IIIH", seen, now, st[1], st[0]))
                return
            await wait(10)

    sw.reset()
    run_task(multitask(sender(), watcher(), race=True))
    raise SystemExit


PHASES = {
    1: atomic,
    2: atomic,
    3: echo,
    4: flood,
    5: flood_async,
    6: sizes,
    7: tail,
    8: offline,
    9: recreate,
    10: watchdog,
    11: unclean,
    12: stored,
    14: heartbeat,
}

print("spike ready")
while True:
    p = phase()
    if p in PHASES:
        PHASES[p](p)
    wait(10)
