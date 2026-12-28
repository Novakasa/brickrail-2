# The hub's side of the hub protocol, shared by every hub program: it keeps
# the program alive while the host's beat arrives, sends the status, and
# hands the program its configuration and desired state. See "The hub
# protocol" in docs/design/hubs.md.
#
# The numbers and byte layouts here are also in the core, in
# brickrail-core/src/hardware/link.rs. Change both together.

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

    `program` has:

    - `config_matches_devices(config)`: whether this configuration has on
      every port the kind of device that is set up there;
    - `set_up_devices(config)`: sets up the devices of a configuration. Pybricks
      allows that only while no tasks run, so it is called between them;
    - `configure(config)`: takes a configuration that matches the devices;
    - `on_desired_state(bytes)`: takes the desired state;
    - `on_tick(ms)`: called every few milliseconds, and must not block;
    - `tasks()`: returns the tasks the program runs beside the beat watch,
      such as one that waits for a sensor;
    - `report()`: returns the report, as bytes;
    - `stop_motors()`: stops every motor;
    - `report_changed`: set by the program when its report changed.
    """
    hub = ThisHub()
    clock = StopWatch()
    app = AppData(MODES)

    stored = hub.system.storage(0, read=2)
    start = (stored[0] + 1) & 0xFF
    header = BUILD + bytes([start, stored[1]])
    hub.system.storage(0, write=bytes([start, END_UNKNOWN]))

    state = {
        "digest": NO_CONFIG,
        "end": None,
        "beat": app.get_bytes(DESIRED, 0),
        "seen": clock.time(),
        "desired": None,
    }

    def status():
        return header + state["digest"] + program.report()

    def beat_is_silent(now):
        # Also hands the program the desired state when the beat brings one.
        value = app.get_bytes(DESIRED, 0)
        if value != state["beat"]:
            state["beat"] = value
            state["seen"] = now
            latest = app.get_bytes(DESIRED)[1:]
            if latest != state["desired"]:
                state["desired"] = latest
                program.on_desired_state(latest)
            return False
        return now - state["seen"] > BEAT_TIMEOUT

    def set_up():
        # Runs while no tasks do. No motor runs here, so a status that
        # blocks on a dying connection only delays the end of the program.
        sent = None
        while True:
            now = clock.time()
            if beat_is_silent(now):
                return END_BEAT_SILENT
            digest = app.get_bytes(CONFIG_DIGEST)
            if digest != NO_CONFIG and digest != state["digest"]:
                program.set_up_devices(app.get_bytes(CONFIG))
                state["digest"] = digest
                return None
            if sent is None or now - sent >= STATUS_INTERVAL:
                try:
                    app.write_bytes(status())
                except Exception:
                    return END_HOST_GONE
                sent = now
            wait(10)

    async def watch_beat():
        # Nothing here may block: this is what ends a program without a host.
        passes = 0
        while True:
            now = clock.time()
            if beat_is_silent(now):
                state["end"] = END_BEAT_SILENT
                return
            program.on_tick(now)
            passes += 1
            if passes % 10 == 0:
                digest = app.get_bytes(CONFIG_DIGEST)
                if digest != state["digest"]:
                    config = app.get_bytes(CONFIG)
                    if not program.config_matches_devices(config):
                        # Back to setting up, with the tasks ended.
                        return
                    program.configure(config)
                    state["digest"] = digest
                    program.report_changed = True
            await wait(10)

    async def send_status():
        while True:
            program.report_changed = False
            try:
                await app.write_bytes(status())
            except Exception:
                state["end"] = END_HOST_GONE
                return
            sent = clock.time()
            while not program.report_changed and clock.time() - sent < STATUS_INTERVAL:
                await wait(10)

    try:
        while state["end"] is None:
            state["end"] = set_up()
            if state["end"] is None:
                run_task(multitask(watch_beat(), send_status(), *program.tasks(), race=True))
                program.stop_motors()
    finally:
        program.stop_motors()
        hub.system.storage(1, write=bytes([state["end"] or END_UNKNOWN]))
    raise SystemExit
