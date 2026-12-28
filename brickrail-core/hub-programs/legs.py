# The pilot hub's leg queue: the driver behaviour a pilot hub carries out
# by itself. See "Pilot hub protocol" in docs/design/drivers.md. Plain
# Python with no hub calls, so it also runs in the tests off the hub.
#
# The byte layouts here are also in the core, in
# brickrail-core/src/hardware/pilot.rs. Change both together.
#
# The leg window: [sequence number of the first leg, u16][count of legs] and
# then each leg as [count of markers, with 0x80 set for facing backward] and
# a byte for each marker, [speed << 4 | colour]. A leg's first marker is the
# one the train has passed already. Colour 0 is any colour.
#
# What the leg queue reports: [legs accepted, u16][markers passed, u16]
# [fault].
#
# The epoch, which goes before both, is the pilot hub's: on a new one it
# resets the leg queue.

SLOW = 0
CRUISE = 1
FAST = 2

FAULT_NONE = 0
FAULT_UNEXPECTED_MARKER = 1
FAULT_NO_SENSOR = 2


class Legs:
    def __init__(self):
        # A fault that no reset clears, such as a missing sensor.
        self.broken = FAULT_NONE
        self.reset()

    def reset(self):
        """Empties the queue, sets the counts to zero and clears a fault."""
        # Each leg is (backward, markers).
        self.queue = []
        # The last marker passed on the front leg.
        self.index = 0
        self.accepted = 0
        self.markers = 0
        self.fault = self.broken
        # What an unexpected marker was: (expected colour, seen colour).
        self.unexpected = None

    def take_leg_window(self, data):
        """Takes the leg window: accepts the legs that are next in turn."""
        if len(data) < 3:
            return
        sequence = data[0] | data[1] << 8
        offset = 3
        for _ in range(data[2]):
            if offset >= len(data):
                break
            count = data[offset] & 0x7F
            end = offset + 1 + count
            if end > len(data):
                break
            if sequence == self.accepted and not self.fault:
                self.queue.append((data[offset] >> 7, bytes(data[offset + 1 : end])))
                self.accepted = (self.accepted + 1) & 0xFFFF
            sequence = (sequence + 1) & 0xFFFF
            offset = end
        self.settle()

    def settle(self):
        # A leg is done when its last marker is passed.
        while self.queue and len(self.queue[0][1]) <= self.index + 1:
            self.queue.pop(0)
            self.index = 0

    def passed(self, colour):
        """The sensor has passed a marker of this colour."""
        if self.fault:
            return
        expected = None
        if self.queue:
            expected = self.queue[0][1][self.index + 1] & 0x0F
        if expected is None or (expected and expected != colour):
            self.fault = FAULT_UNEXPECTED_MARKER
            self.unexpected = (expected, colour)
            return
        self.index += 1
        self.markers = (self.markers + 1) & 0xFFFF
        self.settle()

    def speed(self):
        """What the train is to do now: None to stand, or (speed,
        backward). The speed rule is the one of `target_speed` in the
        core's driver.rs."""
        if self.fault or not self.queue:
            return None
        backward, markers = self.queue[0]
        speed = markers[self.index] >> 4
        remaining = len(markers) - 1 - self.index
        stands = len(self.queue) < 2 or self.queue[1][0] != backward
        if stands and remaining <= 1:
            speed = SLOW
        return (speed, backward)

    def report(self):
        return bytes(
            (
                self.accepted & 0xFF,
                self.accepted >> 8,
                self.markers & 0xFF,
                self.markers >> 8,
                self.fault,
            )
        )
