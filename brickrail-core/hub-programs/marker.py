# Telling markers from what the sensor sees. Plain Python with no hub calls,
# so it also runs off the hub, in the tests and on recorded samples.
#
# A sample is a marker when its chroma, saturation times value, reaches a
# threshold and its hue is within a window of a colour the layout uses. The
# presence of a marker comes first and its colour second: a marker is
# reported once the sensor has left it, with the colour of the sample that
# had the most chroma while the sensor was over it.


def hue_distance(a, b):
    return abs((a - b + 180) % 360 - 180)


class Matcher:
    def __init__(self):
        self.threshold = 3500
        self.window = 30
        # The colours in use: (colour, hue) pairs.
        self.colours = ()
        self.reset()

    def reset(self):
        # The marker the sensor is over: its best sample's chroma, colour
        # and hue, and how many samples it has had.
        self.over = None
        self.samples = 0
        # The same of the marker last reported, for a log.
        self.last = None

    def colour(self, h, s, v):
        """The colour a sample shows, or 0 when it shows no marker."""
        if s * v < self.threshold:
            return 0
        found = 0
        nearest = self.window + 1
        for colour, hue in self.colours:
            distance = hue_distance(hue, h)
            if distance < nearest:
                found = colour
                nearest = distance
        return found

    def feed(self, h, s, v):
        """Takes a sample. Returns the colour of a marker the sensor has
        just left, or 0."""
        colour = self.colour(h, s, v)
        if colour:
            chroma = s * v
            if self.over is None:
                self.samples = 0
            if self.over is None or chroma > self.over[0]:
                self.over = (chroma, colour, h)
            self.samples += 1
            return 0
        if self.over is None:
            return 0
        self.last = self.over + (self.samples,)
        self.over = None
        return self.last[1]
