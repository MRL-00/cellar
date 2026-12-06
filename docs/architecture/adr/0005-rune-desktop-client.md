# ADR 0005: Rune production desktop client

- **Status:** Accepted; supersedes [ADR 0004](0004-gpui-desktop-client.md)
- **Date:** 2026-12-06

## Context

ADR 0004 chose GPUI for the native client, and that migration shipped. Its
limits then became the constraint: GPUI 0.2 is pre-1.0 with a small component
surface, so every control Cellar needs — dense grids, keycaps, menus, split
panes, the SQL editor — is owned code with its own focus, accessibility, and
layout behaviour. GPUI also carries a requirement for Apple's Metal toolchain
in signed macOS builds, which couples release packaging to an SDK component the
app does not otherwise use.

Rune renders through wgpu, ships a control kit (`rune-kit`), and needs no
MetalToolchain on macOS. Its element model compiles views from plain Rust
functions over typed state, which matches how Cellar already separates app
state from the runtime.

## Decision

Rune is the production desktop client, in `apps/desktop-rune`. Rune is pinned
to a git revision rather than a version range while its API is pre-1.0.

UI-independent state, domain models, and pure view logic live in
`crates/cellar-app-core` so they are unit-testable without a window. The
client consumes bounded query pages from `cellar-runtime` directly; there is no
second IPC boundary. SQL is still built by `cellar-sql`, `cellar-diff`, and
typed driver builders, never in view code.

GPUI is removed from the workspace, its CI workflow, and its benchmark
scripts. `apps/desktop-rune` owns the native assets (icons, engine marks,
fonts) that the browser plugin build also reads.

## Consequences

- One native client, one Rust runtime, one Cargo dependency graph without
  GPUI or `gpui-component`.
- Release builds and CI track one pinned toolchain (`1.99.1`) and need no
  Apple MetalToolchain on macOS.
- Rune upgrades are deliberate revision bumps, reviewed against the same
  snapshot scenes that guard layout and duplicate element keys.
- Accessibility remains partly ours: custom controls in `apps/desktop-rune`
  still need broader platform coverage.
