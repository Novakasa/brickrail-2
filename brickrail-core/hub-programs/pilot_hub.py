# The pilot hub program: drives its train by itself, from a queue of legs
# and what its sensor sees. See "Pilot hub protocol" in
# docs/design/drivers.md. The leg queue is in legs.py, the recognition of
# markers in marker.py and the motors in motors.py.
#
# The byte layouts here are also in the core, in
# brickrail-core/src/hardware/pilot.rs. Change both together.
#
# The desired state: [epoch] and then the leg window, as legs.py has it.
# The report: [epoch] and then what the leg queue reports.

from pybricks.parameters import Port
from pybricks.tools import StopWatch, wait

from capture import Capture
from devices import motor_on, sensor_on, short_error_text
from hub_link import run
from legs import FAULT_NO_SENSOR, Legs
from marker import Matcher
from motors import TrainMotor

PORTS = "ABCDEF"

# The configuration: for each port [kind, flags, 0, 0], then [slow, cruise
# and fast duty in percent][acceleration and deceleration in percent per
# second][flags][chroma threshold, u16][hue window in degrees][count of
# colours] and for each colour [colour][hue, u16].
ENTRY = 4
NOTHING = 0
TRAIN_MOTOR = 1
SENSOR = 3
INVERTED = 1
TRAIN = ENTRY * len(PORTS)
CAPTURE = 1

# How long the sensor task rests between samples, in ms.
SAMPLE_REST = 2


class PilotHub:
    report_changed = False

    def __init__(self):
        # The kind of device set up on each port.
        self.kinds = bytes(len(PORTS))
        self.sensor = None
        # The train motor on each port, or None.
        self.motors = [None] * len(PORTS)
        # The duty of slow, cruise and fast.
        self.speeds = bytes(3)
        self.legs = Legs()
        self.matcher = Matcher()
        self.reported = None
        # The epoch the host last gave. A new one stops the train.
        self.epoch = 0
        # Set while the configuration asks for what the sensor sees.
        self.capture = None

    def config_matches_devices(self, config):
        # Every port has the kind of device that is set up on it.
        for i in range(len(PORTS)):
            if config[ENTRY * i] != self.kinds[i]:
                return False
        return True

    def set_up_devices(self, config):
        kinds = bytearray(len(PORTS))
        for i in range(len(PORTS)):
            kind = kinds[i] = config[ENTRY * i]
            if kind != self.kinds[i]:
                self.set_up_port(i, kind)
        self.kinds = bytes(kinds)
        self.configure(config)

    def set_up_port(self, i, kind):
        # Drops what was on the port and sets up what the configuration has
        # there. A device that is not found is printed, and the port stays
        # empty until its kind changes or the program starts again.
        if self.kinds[i] == SENSOR:
            self.sensor = None
        self.motors[i] = None
        if kind == NOTHING:
            return
        try:
            port = getattr(Port, PORTS[i])
            if kind == TRAIN_MOTOR:
                self.motors[i] = TrainMotor(motor_on(port))
            elif kind == SENSOR:
                self.sensor = sensor_on(port)
        except Exception as e:
            name = "train motor" if kind == TRAIN_MOTOR else "sensor"
            print("port %s: no %s found (%s)" % (PORTS[i], name, short_error_text(e)))

    def configure(self, config):
        # What follows the ports: the speeds and how markers are recognized.
        settings = config[TRAIN:]
        for i in range(len(PORTS)):
            motor = self.motors[i]
            if motor is not None:
                motor.turn(-1 if config[ENTRY * i + 1] & INVERTED else 1)
                motor.ramp.acceleration = settings[3]
                motor.ramp.deceleration = settings[4]
        self.speeds = bytes(settings[:3])
        if not settings[5] & CAPTURE:
            self.capture = None
        elif self.capture is None:
            self.capture = Capture()
        self.matcher.threshold = settings[6] | settings[7] << 8
        self.matcher.window = settings[8]
        colours = []
        for i in range(settings[9]):
            entry = 10 + 3 * i
            colours.append((settings[entry], settings[entry + 1] | settings[entry + 2] << 8))
        self.matcher.colours = tuple(colours)
        self.legs.broken = FAULT_NO_SENSOR if self.sensor is None else 0
        self.legs.fault = self.legs.fault or self.legs.broken
        self.set_motor_targets()
        self.note_report()

    def on_desired_state(self, state):
        # A pilot hub's desired state is an epoch and a window of legs.
        if not state:
            return
        if state[0] != self.epoch:
            # The host stops the train, and everything begins again.
            self.epoch = state[0]
            self.legs.reset()
            self.stop_motors()
        self.legs.take_leg_window(state[1:])
        self.set_motor_targets()
        self.note_report()

    def set_motor_targets(self):
        # Sets the duty the motors are to reach from where the leg queue
        # is. A train that is to stand ramps down, unless a fault stops it
        # where it is.
        speed = self.legs.speed()
        duty = 0
        if speed is not None:
            duty = self.speeds[speed[0]]
            if speed[1]:
                duty = -duty
        elif self.legs.fault:
            self.stop_motors()
        for motor in self.motors:
            if motor is not None:
                motor.ramp.target = duty

    def note_report(self):
        # Has the link send a status when the report is another one.
        report = self.report()
        if report != self.reported:
            self.reported = report
            self.report_changed = True

    def on_tick(self, now):
        # Called on every pass of the beat watch, so it must not block.
        for motor in self.motors:
            if motor is not None:
                motor.step(now)

    def tasks(self):
        if self.sensor is None:
            return ()
        return (self.watch_sensor(), self.print_capture())

    async def watch_sensor(self):
        # Nothing here may wait for anything but the sensor.
        clock = StopWatch()
        while True:
            seen = await self.sensor.hsv()
            if self.capture is not None:
                self.capture.keep(clock.time(), seen.h, seen.s, seen.v)
            colour = self.matcher.feed(seen.h, seen.s, seen.v)
            if colour:
                self.passed(colour)
            await wait(SAMPLE_REST)

    def passed(self, colour):
        self.legs.passed(colour)
        if self.legs.unexpected is not None:
            expected = self.legs.unexpected[0]
            chroma, _, hue, samples = self.matcher.last
            print(
                "unexpected marker: passed colour %d, expected %s; chroma %d, hue %d, %d samples"
                % (
                    colour,
                    "no marker" if expected is None else "colour %d" % expected,
                    chroma,
                    hue,
                    samples,
                )
            )
            self.legs.unexpected = None
        self.set_motor_targets()
        self.note_report()
        if self.capture is not None:
            self.capture.marker(colour)

    async def print_capture(self):
        # Prints what was captured a line at a time, since printing holds
        # every task up until the line is on its way.
        while True:
            line = self.capture.line() if self.capture is not None else None
            if line is not None:
                print(line)
            await wait(20)

    def report(self):
        return bytes((self.epoch,)) + self.legs.report()

    def stop_motors(self):
        for motor in self.motors:
            if motor is not None:
                motor.stop()


run(PilotHub())
