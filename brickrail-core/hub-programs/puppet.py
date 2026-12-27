# The puppet hub program: decides nothing and runs what the host sets. See
# "Puppet hub protocol" in docs/design/hubs.md.

from hub_link import run


class Puppet:
    changed = False

    def configure(self, config):
        pass

    def desired(self, state):
        pass

    def report(self):
        return b""

    def stop(self):
        pass


run(Puppet())
