## Orientation

Read `docs/design/` first: `README.md` lists the systems, `architecture.md`
says how core, hosts and UI fit, `layout.md` and `train-simulation.md` define
the domain. Work items are in `docs/STATUS.md`; the stack decisions and their
reasoning are in `docs/rfc/0001-tech-stack-reset.md`.

The core crate (`brickrail-core`) is pure: no I/O, no clock, no async, no
framework. It compiles to native and to `wasm32-unknown-unknown`. Hosts own
all of those concerns and embed the core.

Tools come from the dev shell: `nix develop -c cargo test`. The docs are
linted with `nix develop -c markdownlint-cli2`.

The developer writes the root `README.md`. Never edit it, by any means; if it
looks out of date, say so instead.

<!-- driftless v6 -->
## User-facing text

Every piece of text the web UI shows is an entry in
`web/src/text-entries.ts`, read with `t(key, …)` from `web/src/text.ts`.
Write no text where it is used: the `Text` type and `npm --prefix web run
check` reject it.

The developer reviews every entry, and signs one off by removing its
`placeholder: true`.

- Give every entry you add `placeholder: true`, and put it back on an entry
  whose text you change.
- Never remove `placeholder` yourself.
- Keep an entry's `where` true when you move what shows it.

Opening the UI with `?text` shows placeholders in ⟦brackets⟧.

## Docs & Decisions (driftless)

This project uses the driftless artifact types — overview in the
`driftless:conventions` skill, per-type specs in `driftless:rfc` /
`driftless:adr` / `driftless:design`:

- **RFC** (`docs/rfc/`) — frozen, dated design-reasoning snapshots. Opt-in:
  opened when the developer asks for one.
- **ADR** (`docs/adr/`) — frozen, one decision each (Context / Decision /
  Alternatives). High bar: only genuine architectural decisions.
- **The design** (`docs/design/`: `README.md` root, one file per system)
  — living, high-level description of the systems the developer chose to
  cover; defines their terms. Design changes edit it, code changes never do;
  rewrite, never append.
- **`docs/STATUS.md`** — living per-topic state (one row, one present-tense
  sentence per topic) plus an append-only idea + todo inbox. **Consult it
  when planning; capture todos and ideas there, not in agent memory.** The
  editing verbs are in `driftless:conventions`.

Other documents live freely in `docs/` — driftless defines nothing there.

Freeze rule: only edit what isn't frozen; supersede frozen artifacts, never
rewrite them.

Routing:

- RFCs are opt-in: the developer opens one, usually with
  `/driftless:rfc-session`. Settling a design directly in conversation is
  just as normal — never propose an RFC, and never record that one is
  missing. Where one is open, design reasoning goes there and its conclusions
  to its decision-log.
- A foundational decision in force → an ADR; the altitude gate in
  `driftless:adr` sets the bar.
- What a covered system is, and its vocabulary → the design. A design change
  is one the developer confirmed — in conversation, an RFC, or an ADR; once
  confirmed, edit the design.
- Ideas, todos, open questions and topic state → `STATUS.md` — work and
  questions about the system, never notes about the docs process.
<!-- /driftless -->
