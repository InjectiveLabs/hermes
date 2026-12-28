# Relaying for chains whose validators sign with several keys

A CometBFT validator may have a composite key: a list of keys, such as an Ed25519
key and an ML-DSA-65 key, each of which signs every block. Validators add keys one
at a time, so a set may have validators with one key and validators with two. This
is not the format of [CometBFT PR 6222](https://github.com/cometbft/cometbft/pull/6222).

## What changes for a client

Nothing has to. The headers Hermes builds have the first key of each validator and
its signature, which every `07-tendermint` client verifies. Client IDs, connections
and channels stay as they are.

A client whose chain runs a version of ibc-go that knows composite keys can verify
all keys. It starts with the first header that has them, and from then on refuses
headers without them. Hermes sends such a header when

- the client verified whole keys before: Hermes reads this from the consensus
  state it updates from, there is nothing to configure, or
- the chain that **hosts** the client has `composite_keys = true`:

  ```toml
  [[chains]]
  id = 'injective-1'
  composite_keys = true
  ```

The setting covers every Tendermint client on that chain. It does nothing for
counterparties whose validators have single keys. Once a client verifies whole keys
the setting can be removed. A chain whose ibc-go does not know the added fields
ignores them, but its users pay for the bytes.

## How much a client is protected

If Ed25519 is broken, a client that verifies whole keys still refuses a forged
header while validators with more than 2/3 of the voting power have an ML-DSA key.
Below that share it is as safe as one that verifies first keys only. Relaying goes
on either way. Injective reports the share with
`injectived query staking post-quantum-power`.

## Validators with an ML-DSA-65 key only

A validator may also have one key that is an ML-DSA-65 key. Its key and signature are
in the usual fields of a header, and Hermes verifies them like the others. There is
nothing to configure. The light client on the counterparty has to know ML-DSA-65:
CometBFT has it since v0.38.26 and v0.40, but not in v1.0.x. Injective's CometBFT has it.

## Notes

- With an ML-DSA-65 key a validator adds about 7 KB to a header if it signed: its
  key twice (once for the trusted set) and a signature. Raise `max_gas` and
  `max_tx_size` of the chain that hosts the client for large sets.
- Hermes checks that the keys hash to what the header commits to. It verifies the
  signatures by first keys, unless `trusted_node` is set. The client verifies all.
- The RPC of the counterparty has to be a CometBFT that knows the `multi_key`
  parameter of `commit`, `validators` and `consensus_params`. If a client requires
  whole keys and the node does not have them, the update fails.
- `hermes misbehaviour` builds evidence with first keys only, which a client that
  verifies whole keys refuses. A conflicting header submitted as an update freezes
  such a client.
- `event_source` in `pull` mode avoids decoding votes with several signatures.
