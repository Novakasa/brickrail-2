# The puppet hub program: decides nothing and runs what the host sets. See
# "Puppet hub protocol" in docs/design/hubs.md.
#
# The byte layouts here are also in the core, in
# brickrail-core/src/hardware/puppet.rs. Change both together.

from pybricks.parameters import Port

from devices import motor_on, short_error_text
from hub_link import run
from motors import PulseMotor, TrainMotor

PORTS = "ABCDEF"

# The configuration: for each port [kind, flags, a, b]. For a train motor a
# and b are its acceleration and deceleration in percent per second, zero
# for at once; for a pulse motor the pulse length in 10 ms and the pulse
# strength in percent.
ENTRY = 4
NOTHING = 0
TRAIN_MOTOR = 1
PULSE_MOTOR = 2
INVERTED = 1

# The desired state: a byte for each port. For a train motor a signed duty
# in percent; for a pulse motor the state to be in, 1 or 2, or 0 for none.


class PuppetHub:
    report_changed = False

    def __init__(self):
        n = len(PORTS)
        self.config = bytes(ENTRY * n)
        # What the host wants on each port: a duty or a pulse motor's state.
        self.port_states = bytes(n)
        # What is set up on each port: a TrainMotor, a PulseMotor or None.
        self.devices = [None] * n
        self.now = 0

    def config_matches_devices(self, config):
        # Every port has the kind of device that is set up on it.
        for i in range(len(PORTS)):
            if config[ENTRY * i] != self.config[ENTRY * i]:
                return False
        return True

    def set_up_devices(self, config):
        for i in range(len(PORTS)):
            kind = config[ENTRY * i]
            if kind == self.config[ENTRY * i]:
                continue
            self.devices[i] = None
            if kind == NOTHING:
                continue
            try:
                motor = motor_on(getattr(Port, PORTS[i]))
            except Exception as e:
                print("port %s: no motor found (%s)" % (PORTS[i], short_error_text(e)))
                continue
            self.devices[i] = TrainMotor(motor) if kind == TRAIN_MOTOR else PulseMotor(motor)
        self.configure(config)

    def configure(self, config):
        self.stop_motors()
        self.config = bytes(config[: ENTRY * len(PORTS)])
        self.set_devices()

    def on_desired_state(self, state):
        # A puppet hub's desired state is a byte for each port.
        self.port_states = bytes(state[: len(PORTS)])
        self.set_devices()

    def set_devices(self):
        # Gives each device what the configuration and the desired state
        # hold for its port.
        for i in range(len(PORTS)):
            device = self.devices[i]
            if device is None:
                continue
            kind, flags, a, b = self.config[ENTRY * i : ENTRY * (i + 1)]
            sign = -1 if flags & INVERTED else 1
            value = self.port_states[i]
            if kind == TRAIN_MOTOR:
                device.turn(sign)
                device.ramp.acceleration = a
                device.ramp.deceleration = b
                device.ramp.target = value - 256 if value > 127 else value
            else:
                device.set(value, sign * b, a * 10, self.now)
        self.on_tick(self.now)

    def on_tick(self, now):
        # Called on every pass of the beat watch, so it must not block.
        self.now = now
        for device in self.devices:
            if device is not None:
                device.step(now)

    def tasks(self):
        return ()

    def report(self):
        return b""

    def stop_motors(self):
        for device in self.devices:
            if device is not None:
                device.stop()


run(PuppetHub())
