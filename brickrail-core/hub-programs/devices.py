# Finding the device on a port, whichever of the classes that serve it is
# the one Pybricks accepts there.

from pybricks.pupdevices import ColorDistanceSensor, ColorSensor, DCMotor, Motor


def motor_on(port):
    """The motor on a port, to be run by duty only: one without a rotation
    sensor, such as a train motor, or one with. Raises the second class's
    error when neither is there."""
    try:
        return DCMotor(port)
    except Exception:
        return Motor(port)


def sensor_on(port):
    """The colour sensor on a port: the Color & Distance Sensor or the
    SPIKE color sensor. Raises the second class's error when neither is
    there."""
    try:
        return ColorDistanceSensor(port)
    except Exception:
        return ColorSensor(port)
