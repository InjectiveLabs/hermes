//! Minimal JSON-RPC request/response adapters for endpoints whose full
//! `tendermint-rs` response types fail to deserialize post-quantum validator
//! public key types (such as `ml_dsa_65_ed25519` or `ml_dsa_65`).

use serde::{Deserialize, Serialize};
use tendermint::{abci, block, serializers};

/// Minimal `/consensus_params` request used by Hermes parameter validation.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct BlockConsensusParamsRequest {
    pub height: Option<block::Height>,
}

impl BlockConsensusParamsRequest {
    pub(crate) fn new(height: Option<block::Height>) -> Self {
        Self { height }
    }
}

impl tendermint_rpc::request::RequestMessage for BlockConsensusParamsRequest {
    fn method(&self) -> tendermint_rpc::Method {
        tendermint_rpc::Method::ConsensusParams
    }
}

impl tendermint_rpc::Request for BlockConsensusParamsRequest {
    type Response = BlockConsensusParamsResponse;
}

impl tendermint_rpc::SimpleRequest for BlockConsensusParamsRequest {
    type Output = BlockConsensusParamsResponse;
}

/// Subset of `/consensus_params` needed by Hermes (`block.max_bytes` and
/// `block.max_gas`). Ignores `validator.pub_key_types` and CometBFT v1.0+
/// fields (`synchrony`, `feature`) so PQ validator key types do not break
/// health checks or parameter validation.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub(crate) struct BlockConsensusParamsResponse {
    pub consensus_params: BlockConsensusParams,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub(crate) struct BlockConsensusParams {
    pub block: block::Size,
}

impl tendermint_rpc::Response for BlockConsensusParamsResponse {}

/// Minimal `/block_results` request for CometBFT v0.37/v0.38/v0.40/v1.0+
/// (UTF-8 ABCI event attributes).
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct BlockResultsEventsRequest {
    pub height: Option<block::Height>,
}

impl BlockResultsEventsRequest {
    pub(crate) fn new(height: block::Height) -> Self {
        Self {
            height: Some(height),
        }
    }
}

impl tendermint_rpc::request::RequestMessage for BlockResultsEventsRequest {
    fn method(&self) -> tendermint_rpc::Method {
        tendermint_rpc::Method::BlockResults
    }
}

impl tendermint_rpc::Request for BlockResultsEventsRequest {
    type Response = BlockResultsEventsResponse;
}

impl tendermint_rpc::SimpleRequest for BlockResultsEventsRequest {
    type Output = BlockResultsEventsResponse;
}

/// Subset of `/block_results` containing only block and transaction events.
/// Ignores `validator_updates` and `consensus_param_updates` so blocks that
/// rotate validators to PQ keys or add PQ key types to consensus params do not
/// break event polling or packet queries.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct BlockResultsEventsResponse {
    pub height: block::Height,

    #[serde(default)]
    pub txs_results: Option<Vec<abci::types::ExecTxResult>>,

    #[serde(default)]
    #[serde(deserialize_with = "serializers::nullable::deserialize")]
    pub finalize_block_events: Vec<abci::Event>,

    #[serde(default)]
    pub begin_block_events: Option<Vec<abci::Event>>,

    #[serde(default)]
    pub end_block_events: Option<Vec<abci::Event>>,
}

impl tendermint_rpc::Response for BlockResultsEventsResponse {}

impl BlockResultsEventsResponse {
    pub(crate) fn into_events(mut self) -> Vec<abci::Event> {
        let mut events = vec![];

        if let Some(begin_block_events) = &mut self.begin_block_events {
            events.append(begin_block_events);
        }

        if let Some(txs_results) = &mut self.txs_results {
            for tx_result in txs_results {
                if tx_result.code != abci::Code::Ok {
                    continue;
                }
                events.append(&mut tx_result.events);
            }
        }

        if let Some(end_block_events) = &mut self.end_block_events {
            events.append(end_block_events);
        }

        events.append(&mut self.finalize_block_events);

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tendermint_rpc::Response as _;

    #[test]
    fn decodes_cometbft_v1_pq_consensus_params() {
        let json = r#"{
            "jsonrpc": "2.0",
            "id": 1,
            "result": {
                "block_height": "42",
                "consensus_params": {
                    "block": {
                        "max_bytes": "55600190",
                        "max_gas": "100000000"
                    },
                    "evidence": {
                        "max_age_num_blocks": "100000",
                        "max_age_duration": "172800000000000",
                        "max_bytes": "1048576"
                    },
                    "validator": {
                        "pub_key_types": ["ed25519", "ml_dsa_65", "ml_dsa_65_ed25519"]
                    },
                    "version": {
                        "app": "0"
                    },
                    "synchrony": {
                        "precision": "505000000",
                        "message_delay": "12000000000"
                    },
                    "feature": {
                        "vote_extensions_enable_height": "0",
                        "pbts_enable_height": "0"
                    }
                }
            }
        }"#;

        let parsed = BlockConsensusParamsResponse::from_string(json).unwrap();
        assert_eq!(parsed.consensus_params.block.max_bytes, 55_600_190);
        assert_eq!(parsed.consensus_params.block.max_gas, 100_000_000);
    }

    #[test]
    fn decodes_cometbft_v1_pq_block_results() {
        let json = r#"{
            "jsonrpc": "2.0",
            "id": 1,
            "result": {
                "height": "140",
                "txs_results": [
                    {
                        "code": 0,
                        "data": "",
                        "log": "",
                        "info": "",
                        "gas_wanted": "100000",
                        "gas_used": "50000",
                        "events": [
                            {
                                "type": "send_packet",
                                "attributes": [
                                    { "key": "packet_sequence", "value": "1", "index": true }
                                ]
                            }
                        ],
                        "codespace": ""
                    }
                ],
                "finalize_block_events": [
                    {
                        "type": "coin_received",
                        "attributes": [
                            { "key": "amount", "value": "10inj", "index": true }
                        ]
                    }
                ],
                "validator_updates": [
                    {
                        "pub_key": {
                            "sum": {
                                "type": "tendermint.crypto.PublicKey_Mldsa65Ed25519",
                                "value": { "mldsa65_ed25519": "AAAA" }
                            }
                        },
                        "power": "10"
                    }
                ],
                "consensus_param_updates": {
                    "validator": {
                        "pub_key_types": ["ed25519", "ml_dsa_65_ed25519"]
                    }
                },
                "app_hash": "AA=="
            }
        }"#;

        let parsed = BlockResultsEventsResponse::from_string(json).unwrap();
        assert_eq!(u64::from(parsed.height), 140);
        let events = parsed.into_events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, "send_packet");
        assert_eq!(events[1].kind, "coin_received");
    }
}
