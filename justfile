default:
    @just --list

# Serve the web UI with the Vite dev server; extra args go to Vite (e.g. `just web --host`).
web *args: web-install
    npm --prefix web run dev -- {{ args }}

# Install the web UI's npm dependencies if they are missing.
web-install:
    test -d web/node_modules || npm --prefix web install

# Run every test that needs no hardware.
test: test-hub-programs
    cargo test --workspace

# Run the tests of the hub programs' plain logic, off the hub.
test-hub-programs:
    cd brickrail-core/hub-programs && uv run python -m unittest discover -s tests

# Run the checks that need a powered Pybricks hub running no program, named by its Bluetooth name. No motor runs. With the port of a plugged-in colour sensor, e.g. `just test-hw Crab B`, the pilot hub also takes legs.
test-hw hub sensor="":
    BRICKRAIL_HUB="{{ hub }}" {{ if sensor != "" { "BRICKRAIL_SENSOR_PORT=" + sensor } else { "" } }} cargo test -p brickrail-host --test hardware -- --ignored --test-threads=1 --nocapture

# Reach a hub by hand, e.g. `just hubctl scan` or `just hubctl info <hub name>`.
hubctl *args:
    cargo run -q -p brickrail-host --bin hubctl -- {{ args }}

# Build the web UI and serve it with the daemon on http://localhost:4810; extra args go to the daemon (e.g. `just daemon --hubs fake`).
daemon *args: web-install
    npm --prefix web run build
    cargo run -q -p brickrail-daemon -- {{ args }}

# Build the web UI and run the desktop app, the daemon with a window; extra args are the daemon's (e.g. `just app --hubs fake`).
app *args: web-install
    npm --prefix web run build
    cargo run -q -p brickrail-app -- {{ args }}

# Compile the hub programs the core carries; run after changing anything in brickrail-core/hub-programs.
hub-programs:
    cd brickrail-core/hub-programs && uv run python build.py
