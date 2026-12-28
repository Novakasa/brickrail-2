# Keeping what the sensor saw around a marker, for a look at it off the hub.
# Plain Python with no hub calls, so it also runs in the tests off the hub.

# How many samples are kept, how many more are taken after a marker before
# they are told, and how many go on a line.
KEPT = 48
AFTER = 8
PER_LINE = 4


class Capture:
    """The latest samples, told as lines of text after every marker.

    A line starts with `~`. The first of a marker is `~ marker` and its
    colour; the others hold samples, oldest first, each as ms since the one
    before, hue, saturation and value.
    """

    def __init__(self):
        # Each sample is [ms since the one before][hue, u16][saturation]
        # [value].
        self.kept = bytearray(5 * KEPT)
        self.next = 0
        self.sampled = 0
        # The marker waiting for its samples after it, and how many are
        # still to come.
        self.colour = 0
        self.after = None
        self.lines = []

    def keep(self, now, h, s, v):
        """Takes a sample, seen at `now` in ms."""
        offset = 5 * self.next
        kept = self.kept
        kept[offset] = min(now - self.sampled, 255)
        kept[offset + 1] = h & 0xFF
        kept[offset + 2] = h >> 8
        kept[offset + 3] = s
        kept[offset + 4] = v
        self.sampled = now
        self.next = (self.next + 1) % KEPT
        if self.after is not None:
            self.after -= 1
            if self.after <= 0:
                self.after = None
                self.tell()

    def marker(self, colour):
        """The sensor has passed a marker. One that follows before the last
        one is told is left out."""
        if self.after is None and not self.lines:
            self.colour = colour
            self.after = AFTER

    def tell(self):
        kept = self.kept
        self.lines.append("~ marker %d" % self.colour)
        for start in range(0, KEPT, PER_LINE):
            line = "~"
            for i in range(start, start + PER_LINE):
                offset = 5 * ((self.next + i) % KEPT)
                line += " %d,%d,%d,%d" % (
                    kept[offset],
                    kept[offset + 1] | kept[offset + 2] << 8,
                    kept[offset + 3],
                    kept[offset + 4],
                )
            self.lines.append(line)

    def line(self):
        """The next line to print, or None."""
        return self.lines.pop(0) if self.lines else None
