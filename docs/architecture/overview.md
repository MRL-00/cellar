# Architecture overview

See [SPEC.md](../../SPEC.md) §5 for the canonical architecture and
[ADR 0005](adr/0005-rune-desktop-client.md) for the current Rune desktop
client. [ADR 0004](adr/0004-gpui-desktop-client.md) records the earlier GPUI
decision it supersedes, and the [feature-parity checklist](../gpui-feature-parity.md)
holds the evidence gathered during that migration.

The shipped desktop client is `apps/desktop-rune`, with UI-independent state
and domain models in `crates/cellar-app-core`. Both talk to `cellar-runtime`,
which owns connections, queries, history, and transactions on top of
`cellar-core` traits and the concrete drivers in `crates/cellar-drivers`.
