- Update Tendermint clients of chains whose validators sign with several keys,
  such as Ed25519 and ML-DSA-65. Clients that verify whole keys get them, and the
  per-chain setting `composite_keys` makes the others start. See
  `docs/composite-keys.md`.
  ([\#4439](https://github.com/informalsystems/hermes/pull/4439))
