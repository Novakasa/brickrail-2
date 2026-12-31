"""Tests of the hub programs' plain logic, off the hub.

    just test-hub-programs

"""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent.parent))

from capture import AFTER, KEPT, Capture
from legs import CRUISE, FAST, FAULT_NO_SENSOR, FAULT_UNEXPECTED_MARKER, SLOW, Legs
from marker import Matcher
from motors import PulseMotor, Ramp, TrainMotor

ANY, RED, BLUE = 0, 1, 4
FORWARD, BACKWARD = 0, 1

def window(first, legs):
    data = [first & 0xFF, first >> 8, len(legs)]
    for backward, markers in legs:
        data.append(len(markers) | backward << 7)
        data += [speed << 4 | colour for speed, colour in markers]
    return bytes(data)


THROUGH = (FORWARD, [(CRUISE, ANY), (CRUISE, RED), (FAST, BLUE)])


class RampTest(unittest.TestCase):
    def test_takes_a_change_at_once_without_rates(self):
        ramp = Ramp()
        ramp.target = 70
        self.assertEqual(ramp.step(0), 70)
        ramp.target = -40
        self.assertEqual(ramp.step(10), -40)

    def test_speeds_up_and_slows_down_at_its_rates(self):
        ramp = Ramp()
        ramp.acceleration = 40
        ramp.deceleration = 80
        ramp.target = 60
        self.assertEqual(ramp.step(0), 0)
        self.assertEqual(ramp.step(500), 20)
        self.assertEqual(ramp.step(1000), 40)
        self.assertEqual(ramp.step(5000), 60)
        ramp.target = 20
        self.assertEqual(ramp.step(5250), 40)
        self.assertEqual(ramp.step(6000), 20)

    def test_stands_at_once_whatever_its_rates(self):
        ramp = Ramp()
        ramp.acceleration = 40
        ramp.deceleration = 10
        ramp.target = 40
        ramp.step(0)
        ramp.step(1000)
        ramp.target = 0
        self.assertEqual(ramp.step(1010), 0)
        ramp.target = 40
        self.assertEqual(ramp.step(1510), 20, "and speeds up from the stand")

    def test_turns_around_from_a_stand_at_once(self):
        ramp = Ramp()
        ramp.acceleration = 40
        ramp.deceleration = 10
        ramp.target = 40
        ramp.step(0)
        ramp.step(1000)
        ramp.target = -40
        self.assertEqual(ramp.step(1500), -20)
        self.assertEqual(ramp.step(9000), -40)

    def test_stops_at_once(self):
        ramp = Ramp()
        ramp.deceleration = 10
        ramp.target = 50
        ramp.step(0)
        ramp.stop()
        self.assertEqual(ramp.step(10), 0)


class MatcherTest(unittest.TestCase):
    def matcher(self):
        matcher = Matcher()
        matcher.colours = ((RED, 359), (BLUE, 219))
        return matcher

    def feed(self, matcher, samples):
        return [matcher.feed(*sample) for sample in samples]

    def test_reports_a_marker_once_when_the_sensor_has_left_it(self):
        track = (30, 20, 30)
        red = (358, 90, 80)
        got = self.feed(self.matcher(), [track, red, red, red, track, track])
        self.assertEqual(got, [0, 0, 0, 0, RED, 0])

    def test_takes_the_colour_of_the_sample_with_the_most_chroma(self):
        # The edges of a blue marker read as a weak red.
        edge = (340, 60, 60)
        blue = (220, 95, 90)
        got = self.feed(self.matcher(), [edge, blue, blue, edge, (0, 0, 0)])
        self.assertEqual(got[-1], BLUE)

    def test_a_hue_no_colour_in_use_has_is_no_marker(self):
        grass = (120, 90, 80)
        self.assertEqual(self.feed(self.matcher(), [grass, grass, (0, 0, 0)]), [0, 0, 0])

    def test_a_hue_is_matched_across_zero(self):
        self.assertEqual(self.matcher().colour(5, 90, 80), RED)

    def test_a_weak_sample_is_no_marker(self):
        self.assertEqual(self.matcher().colour(359, 50, 50), 0)


class LegsTest(unittest.TestCase):
    def test_stands_until_it_has_a_leg(self):
        legs = Legs()
        self.assertIsNone(legs.speed())
        self.assertEqual(legs.report(), bytes(5))

    def test_drives_a_leg_and_slows_before_its_stand(self):
        legs = Legs()
        legs.take_leg_window(window(0, [(FORWARD, [(FAST, ANY), (FAST, RED), (FAST, BLUE), (FAST, RED)])]))
        self.assertEqual(legs.speed(), (FAST, FORWARD))
        legs.passed(RED)
        self.assertEqual(legs.speed(), (FAST, FORWARD))
        legs.passed(BLUE)
        self.assertEqual(legs.speed(), (SLOW, FORWARD), "one marker is left")
        legs.passed(RED)
        self.assertIsNone(legs.speed())
        self.assertEqual(legs.report(), bytes([1, 0, 3, 0, 0]))

    def test_goes_straight_on_to_a_next_leg_of_its_facing(self):
        legs = Legs()
        legs.take_leg_window(window(0, [THROUGH, THROUGH]))
        legs.passed(RED)
        self.assertEqual(legs.speed(), (CRUISE, FORWARD), "no stand ahead")
        legs.passed(BLUE)
        self.assertEqual(legs.speed(), (CRUISE, FORWARD), "the next leg's first marker")

    def test_slows_before_a_leg_of_the_other_facing_and_turns_around(self):
        legs = Legs()
        back = (BACKWARD, [(CRUISE, BLUE), (CRUISE, BLUE)])
        legs.take_leg_window(window(0, [THROUGH, back]))
        legs.passed(RED)
        self.assertEqual(legs.speed(), (SLOW, FORWARD))
        legs.passed(BLUE)
        self.assertEqual(legs.speed(), (SLOW, BACKWARD))

    def test_accepts_only_the_next_leg_and_each_leg_once(self):
        legs = Legs()
        once = window(0, [THROUGH])
        legs.take_leg_window(once)
        legs.take_leg_window(once)
        self.assertEqual(len(legs.queue), 1)
        legs.take_leg_window(window(2, [THROUGH]))
        self.assertEqual(legs.accepted, 1, "the leg after the next")
        legs.take_leg_window(window(0, [THROUGH, THROUGH]))
        self.assertEqual(legs.accepted, 2)

    def test_a_leg_without_a_marker_to_pass_is_done_at_once(self):
        legs = Legs()
        legs.take_leg_window(window(0, [(FORWARD, [(CRUISE, ANY)])]))
        self.assertEqual(legs.accepted, 1)
        self.assertIsNone(legs.speed())

    def test_a_marker_of_another_colour_is_a_fault(self):
        legs = Legs()
        legs.take_leg_window(window(0, [THROUGH]))
        legs.passed(BLUE)
        self.assertEqual(legs.fault, FAULT_UNEXPECTED_MARKER)
        self.assertEqual(legs.unexpected, (RED, BLUE))
        self.assertIsNone(legs.speed())
        self.assertEqual(legs.markers, 0)

    def test_any_colour_passes_a_marker_that_names_none(self):
        legs = Legs()
        legs.take_leg_window(window(0, [(FORWARD, [(CRUISE, ANY), (CRUISE, ANY), (CRUISE, ANY)])]))
        legs.passed(BLUE)
        self.assertEqual(legs.fault, 0)
        self.assertEqual(legs.markers, 1)

    def test_a_marker_with_no_leg_is_a_fault(self):
        legs = Legs()
        legs.passed(RED)
        self.assertEqual(legs.fault, FAULT_UNEXPECTED_MARKER)

    def test_a_fault_stays_and_takes_no_leg_until_a_reset(self):
        legs = Legs()
        legs.passed(RED)
        legs.take_leg_window(window(0, [THROUGH]))
        self.assertEqual(legs.accepted, 0)
        legs.reset()
        legs.take_leg_window(window(0, [THROUGH]))
        self.assertEqual(legs.report(), bytes([1, 0, 0, 0, 0]))
        self.assertEqual(legs.speed(), (CRUISE, FORWARD))

    def test_a_reset_empties_the_queue_and_sets_the_counts_to_zero(self):
        legs = Legs()
        legs.take_leg_window(window(0, [THROUGH, THROUGH]))
        legs.passed(RED)
        legs.reset()
        self.assertIsNone(legs.speed())
        self.assertEqual(legs.report(), bytes(5))

    def test_a_missing_sensor_is_a_fault_no_reset_clears(self):
        legs = Legs()
        legs.broken = FAULT_NO_SENSOR
        legs.reset()
        legs.take_leg_window(window(0, [THROUGH]))
        self.assertEqual(legs.fault, FAULT_NO_SENSOR)
        self.assertEqual(legs.accepted, 0)

    def test_a_cut_off_leg_window_does_no_harm(self):
        legs = Legs()
        whole = window(0, [THROUGH, THROUGH])
        for length in range(len(whole)):
            legs.take_leg_window(whole[:length])
        self.assertLessEqual(legs.accepted, 2)


class FakeMotor:
    def __init__(self):
        self.calls = []

    def dc(self, duty):
        self.calls.append(duty)

    def stop(self):
        self.calls.append("stop")


class TrainMotorTest(unittest.TestCase):
    def test_runs_its_motor_only_when_the_duty_changes(self):
        motor = TrainMotor(FakeMotor())
        motor.ramp.target = 50
        motor.step(0)
        motor.step(10)
        self.assertEqual(motor.motor.calls, [50])

    def test_turns_the_other_way_when_told_even_while_it_runs(self):
        motor = TrainMotor(FakeMotor())
        motor.turn(-1)
        motor.ramp.target = 50
        motor.step(0)
        motor.turn(1)
        self.assertEqual(motor.motor.calls, ["stop", -50, 50])

    def test_stops_at_once(self):
        motor = TrainMotor(FakeMotor())
        motor.ramp.deceleration = 10
        motor.ramp.target = 50
        motor.step(0)
        motor.stop()
        motor.step(10)
        self.assertEqual(motor.motor.calls, [50, "stop"])
        self.assertEqual(motor.duty, 0)


class PulseMotorTest(unittest.TestCase):
    def test_pulses_to_a_new_state_for_its_length_and_not_to_the_same(self):
        motor = PulseMotor(FakeMotor())
        motor.set(0, 80, 300, 0)
        self.assertEqual(motor.motor.calls, [], "no state was asked for")
        motor.set(1, 80, 300, 1000)
        motor.step(1299)
        self.assertEqual(motor.motor.calls, [80])
        motor.step(1300)
        self.assertEqual(motor.motor.calls, [80, "stop"])
        motor.set(1, 80, 300, 2000)
        self.assertEqual(motor.motor.calls, [80, "stop"])
        motor.set(2, 80, 300, 3000)
        self.assertEqual(motor.motor.calls, [80, "stop", -80])


class CaptureTest(unittest.TestCase):
    def test_tells_the_samples_around_a_marker_oldest_first(self):
        capture = Capture()
        for i in range(100):
            capture.keep(3 * i, 300 + i % 50, i % 100, 50)
        self.assertIsNone(capture.line())
        capture.marker(4)
        for i in range(100, 100 + AFTER):
            capture.keep(3 * i, 300, 0, 50)
        lines = []
        while (line := capture.line()) is not None:
            lines.append(line)
        self.assertEqual(lines[0], "~ marker 4")
        samples = " ".join(line[2:] for line in lines[1:]).split()
        self.assertEqual(len(samples), KEPT)
        first = 100 + AFTER - KEPT
        self.assertEqual(samples[0], "3,%d,%d,50" % (300 + first % 50, first % 100))
        self.assertEqual(samples[-1], "3,300,0,50")

    def test_leaves_out_a_marker_that_follows_before_the_last_is_told(self):
        capture = Capture()
        capture.marker(1)
        capture.marker(4)
        for i in range(AFTER):
            capture.keep(i, 0, 0, 0)
        capture.marker(4)
        self.assertEqual(capture.line(), "~ marker 1")
        while capture.line() is not None:
            pass
        for i in range(AFTER):
            capture.keep(AFTER + i, 0, 0, 0)
        self.assertIsNone(capture.line())


if __name__ == "__main__":
    unittest.main()
