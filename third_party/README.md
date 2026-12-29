# Patched crates

`tendermint` and `tendermint-proto` 0.40.4 as published on crates.io, plus validator keys and
signatures of type ML-DSA-65. `[patch.crates-io]` in the root `Cargo.toml` selects them, and in
`tools/check-guide/Cargo.toml`, which is not in the workspace.

The change is a backport of
[tendermint-rs#1532](https://github.com/cometbft/tendermint-rs/pull/1532) and
[tendermint-rs#1533](https://github.com/cometbft/tendermint-rs/pull/1533), with the same API.
Those target tendermint-rs 0.41, which needs other versions of prost and tonic than `ibc-proto`
0.51 has. It verifies with the `fips204` crate, because `ml-dsa` needs a newer Rust than this
release of Hermes is built with.

Remove this folder once Hermes uses a tendermint-rs release that has the `mldsa65` feature.
