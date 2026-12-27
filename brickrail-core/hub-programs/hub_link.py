# The hub's side of the hub protocol, shared by every hub program: it keeps
# the program alive while the host's beat arrives, sends the status, and
# hands the program its configuration and desired state. See "The hub
# protocol" in docs/design/hubs.md.
#
# The numbers and byte layouts here are also in the core, in
# brickrail-core/src/hubs/link.rs. Change both together.

from pybricks.hubs import ThisHub
from pybricks.messaging import AppData
from pybricks.tools import StopWatch, multitask, run_task, wait

from _build import BUILD

# The AppData buffer. The host overwrites a region in one write.
DESIRED = 0  # [beat][desired state]
CONFIG_DIGEST = 1  # the digest of the configuration, zero for none
CONFIG = 2  # the configuration
MODES = [(DESIRED, 152), (CONFIG_DIGEST, 4), (CONFIG, 148)]

# How long the beat may stand still before the program ends, in ms.
BEAT_TIMEOUT = 1500
# The longest the status goes unsent, in ms.
STATUS_INTERVAL = 200

# Why the program ended, kept in storage for the next start to report.
END_UNKNOWN = 0
END_BEAT_SILENT = 1
END_HOST_GONE = 2

NO_CONFIG = bytes(4)


def run(program):
    """Runs a hub program until its host goes silent.

    `program` has `configure(bytes)`, `desired(bytes)`, `report()`, which
    returns bytes, `stop()`, which stops every motor, and `changed`, which it
    sets when its report changed.
    """
    hub = ThisHub()
    clock = StopWatch()
    app = AppData(MODES)

    stored = hub.system.storage(0, read=2)
    start = (stored[0] + 1) & 0xFF
    header = BUILD + bytes([start, stored[1]])
    hub.system.storage(0, write=bytes([start, END_UNKNOWN]))

    state = {"digest": NO_CONFIG, "end": END_UNKNOWN}

    async def watch():
        # Nothing here may block: this is what ends a program without a host.
        beat = app.get_bytes(DESIRED, 0)
        desired = None
        seen = clock.time()
        passes = 0
        while True:
            now = clock.time()
            value = app.get_bytes(DESIRED, 0)
            if value != beat:
                beat = value
                seen = now
                latest = app.get_bytes(DESIRED)[1:]
                if latest != desired:
                    desired = latest
                    program.desired(desired)
            elif now - seen > BEAT_TIMEOUT:
                state["end"] = END_BEAT_SILENT
                return
            passes += 1
            if passes % 10 == 0:
                digest = app.get_bytes(CONFIG_DIGEST)
                if digest != state["digest"]:
                    program.configure(app.get_bytes(CONFIG))
                    state["digest"] = digest
                    program.changed = True
            await wait(10)

    async def send():
        while True:
            program.changed = False
            try:
                await app.write_bytes(header + state["digest"] + program.report())
            except Exception:
                state["end"] = END_HOST_GONE
                return
            sent = clock.time()
            while not program.changed and clock.time() - sent < STATUS_INTERVAL:
                await wait(10)

    try:
        run_task(multitask(watch(), send(), race=True))
    finally:
        program.stop()
        hub.system.storage(1, write=bytes([state["end"]]))
    raise SystemExit
