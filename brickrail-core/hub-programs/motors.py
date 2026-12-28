# A train motor's duty on its way to a target. Plain Python with no hub
# calls, so it also runs in the tests off the hub.


class Ramp:
    """A duty in percent that moves toward its target at a limited rate.

    The rates are in percent per second, one for speeding up and one for
    slowing down. A rate of zero takes the change at once.
    """

    def __init__(self):
        self.target = 0
        self.acceleration = 0
        self.deceleration = 0
        # The duty now, in thousandths of a percent, and when it was last
        # stepped, in ms.
        self.milli = 0
        self.stepped = None

    def stop(self):
        """Stands at once, whatever the rates."""
        self.target = 0
        self.milli = 0

    def step(self, now):
        """Moves the duty on to `now`, in ms, and returns it."""
        elapsed = 0 if self.stepped is None else now - self.stepped
        self.stepped = now
        value = self.milli
        # Twice, since a change of direction slows to a stand first.
        for _ in range(2):
            goal = self.target * 1000
            if value == goal:
                break
            turns = value and (value > 0) != (goal > 0)
            if turns or abs(goal) < abs(value):
                rate = self.deceleration
                if turns:
                    goal = 0
            else:
                rate = self.acceleration
            reach = rate * elapsed
            elapsed = 0
            if not rate or abs(goal - value) <= reach:
                value = goal
            elif goal > value:
                value += reach
            else:
                value -= reach
        self.milli = value
        duty = (abs(value) + 500) // 1000
        return duty if value >= 0 else -duty


class TrainMotor:
    """One train motor, run at a duty that ramps toward its target."""

    def __init__(self, motor):
        self.motor = motor
        self.sign = 1
        self.ramp = Ramp()
        # The duty the motor runs at now, before its sign.
        self.duty = 0

    def turn(self, sign):
        """Sets which way the motor turns: 1, or -1 for the other way."""
        if sign != self.sign:
            self.sign = sign
            self.run(self.duty)

    def step(self, now):
        """Moves the motor on to `now`, in ms."""
        duty = self.ramp.step(now)
        if duty != self.duty:
            self.run(duty)

    def stop(self):
        """Stands at once."""
        self.ramp.stop()
        self.run(0)

    def run(self, duty):
        self.duty = duty
        if duty:
            self.motor.dc(self.sign * duty)
        else:
            self.motor.stop()


class PulseMotor:
    """One pulse motor: pulsed one way or the other to change its state."""

    def __init__(self, motor):
        self.motor = motor
        # The state it was last pulsed to, 1 or 2, or 0 for none yet.
        self.pulsed = 0
        # When the running pulse ends, in ms.
        self.end = None

    def set(self, state, duty, length, now):
        """Pulses the motor to `state` unless it was last pulsed there.
        `duty` is the pulse toward state 1, and `length` is in ms."""
        if state in (1, 2) and state != self.pulsed:
            self.pulsed = state
            self.motor.dc(duty if state == 1 else -duty)
            self.end = now + length

    def step(self, now):
        """Ends a pulse that has lasted its length."""
        if self.end is not None and now >= self.end:
            self.stop()

    def stop(self):
        self.end = None
        self.motor.stop()
