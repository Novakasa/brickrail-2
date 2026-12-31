"""Tests that load the hub programs themselves, off the hub, against a
stand-in for `pybricks` and for the hub link. They call every hook the link
calls, so a name that is wrong in a program fails here and not on a hub.
"""
import importlib
import sys
import types
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent))


class FakeMotor:
    def __init__(self, port):
        if port in missing:
            raise OSError(19, "a long message about a missing device")
        self.port = port
        self.duty = 0
        motors[port] = self

    def dc(self, duty):
        self.duty = duty

    def stop(self):
        self.duty = 0


class FakeSensor:
    def __init__(self, port):
        if port in missing:
            raise OSError(19, "a long message about a missing device")


class Clock:
    def time(self):
        return 0


# The ports nothing is plugged into, and the motors that were set up.
missing = set()
motors = {}
# The program each module handed to the link's `run`.
programs = {}


def stand_ins():
    pybricks = types.ModuleType("pybricks")
    parameters = types.ModuleType("pybricks.parameters")
    parameters.Port = types.SimpleNamespace(**{letter: letter for letter in "ABCDEF"})
    pupdevices = types.ModuleType("pybricks.pupdevices")
    pupdevices.DCMotor = FakeMotor
    pupdevices.Motor = FakeMotor
    pupdevices.ColorDistanceSensor = FakeSensor
    pupdevices.ColorSensor = FakeSensor
    tools = types.ModuleType("pybricks.tools")
    tools.StopWatch = Clock
    tools.wait = lambda ms: None
    hub_link = types.ModuleType("hub_link")
    hub_link.run = lambda program: programs.__setitem__(type(program).__name__, program)
    sys.modules.update(
        {
            "pybricks": pybricks,
            "pybricks.parameters": parameters,
            "pybricks.pupdevices": pupdevices,
            "pybricks.tools": tools,
            "hub_link": hub_link,
        }
    )


def load(module, name):
    stand_ins()
    missing.clear()
    motors.clear()
    sys.modules.pop("devices", None)
    sys.modules.pop(module, None)
    importlib.import_module(module)
    return programs[name]


def ports(*entries):
    config = bytearray(24)
    for letter, entry in entries:
        first = 4 * "ABCDEF".index(letter)
        config[first : first + len(entry)] = bytes(entry)
    return bytes(config)


# A train motor on A, inverted, and a sensor on B; speeds 40, 70 and 100 with
# no ramp; red and blue. As `PilotConfig::encode` in the core writes it.
PILOT_CONFIG = ports(("A", [1, 1]), ("B", [3])) + bytes(
    [40, 70, 100, 0, 0, 1, 0xAC, 0x0D, 30, 2, 1, 0x67, 0x01, 4, 219, 0]
)
# The byte strings named GOLDEN are also in the tests of the core's
# `hardware/pilot.rs`, which checks that the core writes and reads exactly them.
#
# Epoch 3, first sequence number 0, two legs: forward over any at cruise,
# red at cruise, blue at slow; then backward over blue at slow, blue at fast.
GOLDEN_DESIRED = bytes([3, 0, 0, 2, 3, 0x10, 0x11, 0x04, 0x82, 0x04, 0x24])
# Epoch 3, one leg accepted, two markers passed, an unexpected marker.
GOLDEN_REPORT = bytes([3, 1, 0, 2, 0, 1])

# Epoch 0, one leg from sequence number 0: forward at cruise past red, then
# blue.
ONE_LEG = bytes([0, 0, 0, 1, 3, 0x10, 0x11, 0x14])


class PilotHubTest(unittest.TestCase):
    def test_every_hook_runs_and_the_train_drives_its_leg(self):
        hub = load("pilot_hub", "PilotHub")
        self.assertFalse(hub.config_matches_devices(PILOT_CONFIG))
        hub.set_up_devices(PILOT_CONFIG)
        self.assertTrue(hub.config_matches_devices(PILOT_CONFIG))
        hub.configure(PILOT_CONFIG)
        tasks = hub.tasks()
        self.assertEqual(len(tasks), 2)
        for task in tasks:
            task.close()
        self.assertEqual(hub.report(), bytes(6))

        hub.on_desired_state(ONE_LEG)
        hub.on_tick(10)
        self.assertEqual(motors["A"].duty, -70, "cruise, inverted")
        self.assertTrue(hub.report_changed)
        self.assertEqual(hub.report(), bytes([0, 1, 0, 0, 0, 0]))

        hub.passed(1)
        hub.on_tick(20)
        self.assertEqual(motors["A"].duty, -40, "slow before the stand")
        hub.passed(4)
        hub.on_tick(30)
        self.assertEqual(motors["A"].duty, 0)
        self.assertEqual(hub.report(), bytes([0, 1, 0, 2, 0, 0]))
        self.assertEqual(hub.capture.line(), None, "the samples after it are still to come")

    def test_the_golden_desired_state_is_read(self):
        hub = load("pilot_hub", "PilotHub")
        hub.set_up_devices(PILOT_CONFIG)
        hub.on_desired_state(GOLDEN_DESIRED)
        self.assertEqual(hub.epoch, 3)
        self.assertEqual(
            hub.legs.queue, [(0, bytes([0x10, 0x11, 0x04])), (1, bytes([0x04, 0x24]))]
        )

    def test_the_golden_report_is_written(self):
        hub = load("pilot_hub", "PilotHub")
        hub.set_up_devices(PILOT_CONFIG)
        # Epoch 3, one leg: past red, red and blue.
        hub.on_desired_state(bytes([3, 0, 0, 1, 4, 0x10, 0x11, 0x11, 0x14]))
        hub.passed(1)
        hub.passed(1)
        hub.matcher.last = (5000, 1, 0, 20)
        hub.passed(1)
        self.assertEqual(hub.report(), GOLDEN_REPORT)

    def test_a_train_stops_at_its_last_marker_at_once(self):
        hub = load("pilot_hub", "PilotHub")
        slow_to_stop = bytearray(PILOT_CONFIG)
        slow_to_stop[24 + 4] = 10
        hub.set_up_devices(bytes(slow_to_stop))
        hub.on_desired_state(ONE_LEG)
        hub.on_tick(10)
        hub.passed(1)
        hub.on_tick(5000)
        self.assertEqual(motors["A"].duty, -40)

        hub.passed(4)
        self.assertEqual(motors["A"].duty, 0, "no ramp down, and no tick to wait for")

    def test_a_new_epoch_stops_the_train_at_once_and_begins_again(self):
        hub = load("pilot_hub", "PilotHub")
        slow_to_stop = bytearray(PILOT_CONFIG)
        slow_to_stop[24 + 4] = 10
        hub.set_up_devices(bytes(slow_to_stop))
        hub.on_desired_state(ONE_LEG)
        hub.on_tick(10)
        hub.passed(1)
        self.assertEqual(motors["A"].duty, -70)

        hub.on_desired_state(bytes([1, 0, 0, 0]))
        self.assertEqual(motors["A"].duty, 0, "no ramp down")
        self.assertEqual(hub.report(), bytes([1, 0, 0, 0, 0, 0]))
        self.assertEqual(hub.legs.queue, [])

    def test_an_unexpected_marker_and_a_stop_stand_the_train(self):
        hub = load("pilot_hub", "PilotHub")
        hub.set_up_devices(PILOT_CONFIG)
        hub.on_desired_state(ONE_LEG)
        hub.on_tick(10)
        hub.matcher.last = (5000, 4, 216, 20)
        hub.passed(4)
        hub.on_tick(20)
        self.assertEqual(motors["A"].duty, 0)
        self.assertEqual(hub.report()[5], 1)

        hub.on_desired_state(bytes([1]) + ONE_LEG[1:])
        hub.on_tick(30)
        self.assertEqual(motors["A"].duty, -70)
        hub.stop_motors()
        self.assertEqual(motors["A"].duty, 0)

    def test_a_missing_sensor_is_a_fault_and_a_missing_motor_is_left_out(self):
        hub = load("pilot_hub", "PilotHub")
        missing.update("AB")
        hub.set_up_devices(PILOT_CONFIG)
        self.assertEqual(hub.tasks(), ())
        hub.on_desired_state(ONE_LEG)
        hub.on_tick(10)
        self.assertEqual(hub.report(), bytes([0, 0, 0, 0, 0, 2]))
        hub.stop_motors()


class PuppetHubTest(unittest.TestCase):
    # A train motor on A and a pulse motor on C: 300 ms at 80 percent.
    CONFIG = ports(("A", [1, 0, 0, 0]), ("C", [2, 0, 30, 80]))

    def test_every_hook_runs_and_the_motors_do_as_they_are_told(self):
        hub = load("puppet_hub", "PuppetHub")
        self.assertFalse(hub.config_matches_devices(self.CONFIG))
        hub.set_up_devices(self.CONFIG)
        self.assertTrue(hub.config_matches_devices(self.CONFIG))
        hub.configure(self.CONFIG)
        self.assertEqual(hub.tasks(), ())
        self.assertEqual(hub.report(), b"")

        hub.on_tick(1000)
        hub.on_desired_state(bytes([50, 0, 2, 0, 0, 0]))
        self.assertEqual(motors["A"].duty, 50)
        self.assertEqual(motors["C"].duty, -80)
        hub.on_tick(1299)
        self.assertEqual(motors["C"].duty, -80)
        hub.on_tick(1300)
        self.assertEqual(motors["C"].duty, 0, "the pulse is over")

        hub.on_desired_state(bytes([206, 0, 2, 0, 0, 0]))
        self.assertEqual(motors["A"].duty, -50)
        self.assertEqual(motors["C"].duty, 0, "the same state pulses nothing")
        hub.stop_motors()
        self.assertEqual(motors["A"].duty, 0)

    def test_a_port_with_no_motor_is_left_out(self):
        hub = load("puppet_hub", "PuppetHub")
        missing.add("A")
        hub.set_up_devices(self.CONFIG)
        hub.on_desired_state(bytes([50, 0, 1, 0, 0, 0]))
        hub.on_tick(10)
        self.assertEqual(motors["C"].duty, 80)
        self.assertNotIn("A", motors)


if __name__ == "__main__":
    unittest.main()
