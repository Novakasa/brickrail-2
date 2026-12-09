default:
    @just --list

# Serve the web UI with the Vite dev server; extra args go to Vite (e.g. `just web --host`).
web *args: web-install
    npm --prefix web run dev -- {{ args }}

# Install the web UI's npm dependencies if they are missing.
web-install:
    test -d web/node_modules || npm --prefix web install
