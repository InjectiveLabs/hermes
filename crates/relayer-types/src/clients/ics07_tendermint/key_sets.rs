//! ICS-07 headers of chains whose validators sign with several keys.
//!
//! A CometBFT validator may have a composite key: a list of keys, such as an
//! Ed25519 key and an ML-DSA-65 key, each of which signs. The usual ICS-07
//! header has the first key of each validator and the signature by it, which is
//! what a client that knows no composite keys verifies. The fields added here
//! hold the whole keys, the signatures by the other keys, and the message that
//! binds the key sets to the header. Their field numbers are in the range a
//! Cosmos SDK transaction decoder that does not know them drops, so either kind
//! of client accepts the result.
//!
//! tendermint-rs models single keys only, hence the wire types of this module.
//! Nothing here verifies signatures: the client on chain does.

use ibc_proto::google::protobuf::Any;
use ibc_proto::ibc::core::client::v1::Height as RawHeight;
use prost::Message;
use serde::Deserialize as _;
use serde_derive::Deserialize;
use serde_json::Value;
use tendermint::crypto::{default::Sha256, Sha256 as _};
use tendermint::merkle::simple_hash_from_byte_vectors;
use tendermint_proto::{
    google::protobuf::Timestamp,
    serializers::{bytes::base64string, bytes::hexstring, from_str},
    types::{BlockId, Header as RawBlockHeader, ValidatorSet},
};

use super::header::TENDERMINT_HEADER_TYPE_URL;

/// `ibc.lightclients.tendermint.v1.Header`
#[derive(Clone, PartialEq, Message)]
struct Header {
    #[prost(message, optional, tag = "1")]
    signed_header: Option<SignedHeader>,
    #[prost(message, optional, tag = "2")]
    validator_set: Option<ValidatorSet>,
    #[prost(message, optional, tag = "3")]
    trusted_height: Option<RawHeight>,
    #[prost(message, optional, tag = "4")]
    trusted_validators: Option<ValidatorSet>,
    /// Whole keys, in the order of `validator_set`. Empty if none is composite.
    #[prost(message, repeated, tag = "1024")]
    validator_keys: Vec<PublicKey>,
    /// Whole keys, in the order of `trusted_validators`. Empty if none is composite.
    #[prost(message, repeated, tag = "1025")]
    trusted_validator_keys: Vec<PublicKey>,
    /// The message the consensus hash of the header is the hash of.
    #[prost(message, optional, tag = "1026")]
    hashed_params: Option<HashedParams>,
}

#[derive(Clone, PartialEq, Message)]
struct SignedHeader {
    #[prost(message, optional, tag = "1")]
    header: Option<RawBlockHeader>,
    #[prost(message, optional, tag = "2")]
    commit: Option<Commit>,
}

#[derive(Clone, PartialEq, Message)]
struct Commit {
    #[prost(int64, tag = "1")]
    height: i64,
    #[prost(int32, tag = "2")]
    round: i32,
    #[prost(message, optional, tag = "3")]
    block_id: Option<BlockId>,
    #[prost(message, repeated, tag = "4")]
    signatures: Vec<CommitSig>,
    /// Signatures by the keys after the first. Empty, or one list per signature.
    #[prost(message, repeated, tag = "1025")]
    extra_signatures: Vec<SignatureList>,
}

#[derive(Clone, PartialEq, Message)]
struct CommitSig {
    #[prost(int32, tag = "1")]
    block_id_flag: i32,
    #[prost(bytes = "vec", tag = "2")]
    validator_address: Vec<u8>,
    #[prost(message, required, tag = "3")]
    timestamp: Timestamp,
    #[prost(bytes = "vec", tag = "4")]
    signature: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
struct SignatureList {
    #[prost(bytes = "vec", repeated, tag = "1")]
    signatures: Vec<Vec<u8>>,
}

/// `cometbft.types.v1.HashedParams`
#[derive(Clone, PartialEq, Message, Deserialize)]
struct HashedParams {
    #[prost(int64, tag = "1")]
    #[serde(with = "from_str", default)]
    block_max_bytes: i64,
    #[prost(int64, tag = "2")]
    #[serde(with = "from_str", default)]
    block_max_gas: i64,
    #[prost(bytes = "vec", tag = "3")]
    #[serde(with = "base64string", default)]
    key_set_hash: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    #[serde(with = "base64string", default)]
    next_key_set_hash: Vec<u8>,
}

/// `cometbft.crypto.v1.PublicKey`
#[derive(Clone, PartialEq, Message)]
struct PublicKey {
    #[prost(oneof = "Key", tags = "1, 2, 4, 5")]
    sum: Option<Key>,
}

#[derive(Clone, PartialEq, prost::Oneof)]
enum Key {
    #[prost(bytes, tag = "1")]
    Ed25519(Vec<u8>),
    #[prost(bytes, tag = "2")]
    Secp256k1(Vec<u8>),
    #[prost(bytes, tag = "4")]
    MlDsa65(Vec<u8>),
    #[prost(message, tag = "5")]
    Composite(CompositeKey),
}

#[derive(Clone, PartialEq, Message)]
struct CompositeKey {
    #[prost(bytes = "vec", tag = "1")]
    address: Vec<u8>,
    #[prost(message, repeated, tag = "2")]
    keys: Vec<CompositeKeyMember>,
}

#[derive(Clone, PartialEq, Message)]
struct CompositeKeyMember {
    #[prost(string, tag = "1")]
    key_type: String,
    #[prost(bytes = "vec", tag = "2")]
    key_bytes: Vec<u8>,
    #[prost(int32, tag = "3")]
    status: i32,
}

#[derive(Clone, PartialEq, Message)]
struct SimpleValidator {
    #[prost(message, optional, tag = "1")]
    pub_key: Option<PublicKey>,
    #[prost(int64, tag = "2")]
    voting_power: i64,
}

/// The one field of an ICS-07 consensus state that ibc-proto does not have.
#[derive(Clone, PartialEq, Message)]
struct ConsensusStateKeySet {
    #[prost(bytes = "vec", tag = "4")]
    next_key_set_hash: Vec<u8>,
}

/// The JSON of the same messages, as the RPC returns them with `multi_key`.
mod json {
    use super::*;

    #[derive(Deserialize)]
    pub struct Commit {
        #[serde(with = "from_str")]
        pub height: i64,
        pub round: i32,
        pub block_id: BlockId,
        pub signatures: Vec<CommitSig>,
    }

    #[derive(Deserialize)]
    pub struct CommitSig {
        pub block_id_flag: i32,
        #[serde(with = "hexstring")]
        pub validator_address: Vec<u8>,
        pub timestamp: Timestamp,
        #[serde(with = "base64string")]
        pub signature: Vec<u8>,
        #[serde(default)]
        pub extra_signatures: Vec<Bytes>,
    }

    #[derive(Deserialize)]
    #[serde(transparent)]
    pub struct Bytes(#[serde(with = "base64string")] pub Vec<u8>);

    #[derive(Deserialize)]
    pub struct Validator {
        #[serde(with = "hexstring")]
        pub address: Vec<u8>,
        pub pub_key: PublicKey,
    }

    #[derive(Deserialize)]
    #[serde(tag = "type", content = "value")]
    pub enum PublicKey {
        #[serde(rename = "tendermint/PubKeyEd25519")]
        Ed25519(Bytes),
        #[serde(rename = "tendermint/PubKeySecp256k1")]
        Secp256k1(Bytes),
        #[serde(rename = "cometbft/PubKeyMlDsa65")]
        MlDsa65(Bytes),
        #[serde(rename = "cometbft/PubKeyComposite")]
        Composite(CompositeKey),
    }

    #[derive(Deserialize)]
    pub struct CompositeKey {
        #[serde(with = "hexstring")]
        pub address: Vec<u8>,
        pub keys: Vec<Member>,
    }

    #[derive(Deserialize)]
    pub struct Member {
        pub key: PublicKey,
        pub status: Status,
    }

    #[derive(Clone, Copy, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum Status {
        Announced = 1,
        Required = 2,
        Retired = 3,
    }
}

impl TryFrom<json::PublicKey> for PublicKey {
    type Error = String;

    fn try_from(key: json::PublicKey) -> Result<Self, String> {
        let sum = match key {
            json::PublicKey::Ed25519(k) => Key::Ed25519(k.0),
            json::PublicKey::Secp256k1(k) => Key::Secp256k1(k.0),
            json::PublicKey::MlDsa65(k) => Key::MlDsa65(k.0),
            json::PublicKey::Composite(k) => Key::Composite(CompositeKey {
                address: k.address,
                keys: k
                    .keys
                    .into_iter()
                    .map(|member| {
                        // The names of ValidatorParams.pub_key_types.
                        let (key_type, key_bytes) = match member.key {
                            json::PublicKey::Ed25519(k) => ("ed25519", k.0),
                            json::PublicKey::Secp256k1(k) => ("secp256k1", k.0),
                            json::PublicKey::MlDsa65(k) => ("ml_dsa_65", k.0),
                            json::PublicKey::Composite(_) => {
                                return Err("composite key inside a composite key".to_string())
                            }
                        };
                        Ok(CompositeKeyMember {
                            key_type: key_type.to_string(),
                            key_bytes,
                            status: member.status as i32,
                        })
                    })
                    .collect::<Result<_, _>>()?,
            }),
        };
        Ok(Self { sum: Some(sum) })
    }
}

impl From<json::Commit> for Commit {
    fn from(commit: json::Commit) -> Self {
        let mut signatures = Vec::with_capacity(commit.signatures.len());
        let mut extra_signatures = Vec::with_capacity(commit.signatures.len());
        for sig in commit.signatures {
            signatures.push(CommitSig {
                block_id_flag: sig.block_id_flag,
                validator_address: sig.validator_address,
                timestamp: sig.timestamp,
                signature: sig.signature,
            });
            extra_signatures.push(SignatureList {
                signatures: sig.extra_signatures.into_iter().map(|s| s.0).collect(),
            });
        }
        if extra_signatures.iter().all(|l| l.signatures.is_empty()) {
            extra_signatures.clear();
        }
        Self {
            height: commit.height,
            round: commit.round,
            block_id: Some(commit.block_id),
            signatures,
            extra_signatures,
        }
    }
}

/// The whole keys of the validators in `set`, in its order, taken from RPC
/// validators in any order.
fn whole_keys(set: &ValidatorSet, validators: &[Value]) -> Result<Vec<PublicKey>, String> {
    let mut by_address = std::collections::HashMap::with_capacity(validators.len());
    for validator in validators {
        let validator = json::Validator::deserialize(validator)
            .map_err(|e| format!("invalid validator: {e}"))?;
        by_address.insert(validator.address, PublicKey::try_from(validator.pub_key)?);
    }
    if by_address.len() != set.validators.len() {
        return Err(format!(
            "whole keys of {} validators for a set of {}",
            by_address.len(),
            set.validators.len()
        ));
    }
    set.validators
        .iter()
        .map(|v| {
            by_address
                .remove(&v.address)
                .ok_or_else(|| "no whole key for a validator of the set".to_string())
        })
        .collect()
}

/// The root over the whole keys and voting powers of the set.
fn key_set_hash(set: &ValidatorSet, keys: &[PublicKey]) -> [u8; 32] {
    let leaves: Vec<_> = set
        .validators
        .iter()
        .zip(keys)
        .map(|(v, key)| {
            SimpleValidator {
                pub_key: Some(key.clone()),
                voting_power: v.voting_power,
            }
            .encode_to_vec()
        })
        .collect();
    simple_hash_from_byte_vectors::<Sha256>(&leaves)
}

/// What a header field needs of keys: nothing if no validator has a composite one.
fn if_composite(keys: Vec<PublicKey>) -> Vec<PublicKey> {
    if keys
        .iter()
        .any(|k| matches!(k.sum, Some(Key::Composite(_))))
    {
        keys
    } else {
        vec![]
    }
}

/// The height of the ICS-07 header and the height it is verified from.
pub fn heights(header: &Any) -> Result<(u64, u64), String> {
    let header = decode(header)?;
    let height = header
        .signed_header
        .and_then(|h| h.header)
        .and_then(|h| u64::try_from(h.height).ok())
        .ok_or("header without a height")?;
    let trusted = header
        .trusted_height
        .ok_or("header without a trusted height")?;
    Ok((height, trusted.revision_height))
}

fn decode(header: &Any) -> Result<Header, String> {
    if header.type_url != TENDERMINT_HEADER_TYPE_URL {
        return Err(format!("not an ICS-07 header: {}", header.type_url));
    }
    Header::decode(header.value.as_slice()).map_err(|e| format!("invalid header: {e}"))
}

/// Whether the `hashed_params` of an RPC `consensus_params` result commit to a
/// key set, of the validators of their height or of the next one.
pub fn commits_to_key_set(hashed_params: &Value) -> Result<bool, String> {
    if hashed_params.is_null() {
        return Ok(false);
    }
    let params = HashedParams::deserialize(hashed_params)
        .map_err(|e| format!("invalid hashed params: {e}"))?;
    Ok(!params.key_set_hash.is_empty() || !params.next_key_set_hash.is_empty())
}

/// Whether an ICS-07 consensus state has the key set hash of the validators that
/// follow it. A header verified from it then needs whole keys.
pub fn requires_key_sets(consensus_state: &Any) -> Result<bool, String> {
    ConsensusStateKeySet::decode(consensus_state.value.as_slice())
        .map(|state| !state.next_key_set_hash.is_empty())
        .map_err(|e| format!("invalid consensus state: {e}"))
}

/// Add the whole keys of the validators to an ICS-07 header.
///
/// The arguments are RPC results requested with `multi_key`: the commit and the
/// hashed parameters at the height of the header, the validators at that height,
/// and the validators at the height after the trusted one.
pub fn with_key_sets(
    header: &Any,
    commit: &Value,
    hashed_params: &Value,
    validators: &[Value],
    trusted_validators: &[Value],
) -> Result<Any, String> {
    let mut header = decode(header)?;
    let signed_header = header
        .signed_header
        .as_mut()
        .ok_or("header without a signed header")?;
    let block_header = signed_header
        .header
        .as_ref()
        .ok_or("signed header without a header")?;

    // The signatures have to come from one commit. The node may return another
    // one than it did for the header, with other signatures for the same block.
    let commit: Commit = json::Commit::deserialize(commit)
        .map_err(|e| format!("invalid commit: {e}"))?
        .into();
    if signed_header.commit.as_ref().map(|c| &c.block_id) != Some(&commit.block_id) {
        return Err("commit is for another block than the header".to_string());
    }

    let params = HashedParams::deserialize(hashed_params)
        .map_err(|e| format!("invalid hashed params: {e}"))?;
    if block_header.consensus_hash != Sha256::digest(params.encode_to_vec()) {
        return Err("hashed params do not hash to the consensus hash of the header".to_string());
    }

    let set = header
        .validator_set
        .as_ref()
        .ok_or("header without a validator set")?;
    let trusted_set = header
        .trusted_validators
        .as_ref()
        .ok_or("header without a trusted validator set")?;
    let keys = whole_keys(set, validators)?;
    if !params.key_set_hash.is_empty() && params.key_set_hash != key_set_hash(set, &keys) {
        return Err("validator keys do not hash to the key set hash of the header".to_string());
    }

    header.trusted_validator_keys = if_composite(whole_keys(trusted_set, trusted_validators)?);
    header.validator_keys = if_composite(keys);
    header.hashed_params = Some(params);
    signed_header.commit = Some(commit);

    Ok(Any {
        type_url: TENDERMINT_HEADER_TYPE_URL.to_string(),
        value: header.encode_to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use subtle_encoding::base64;

    /// Made by ibc-go and CometBFT: an ICS-07 header as Hermes builds it, the
    /// RPC results for it, and the header with whole keys that ibc-go encodes.
    /// Of the three validators one has a composite key and signed with both
    /// keys, and one did not sign. When the client was last updated, no
    /// validator had a composite key.
    struct Fixture(Value);

    impl Fixture {
        fn load() -> Self {
            let json = include_str!("../../../tests/support/key_sets.json");
            Self(serde_json::from_str(json).unwrap())
        }

        fn any(&self, field: &str) -> Any {
            Any {
                type_url: TENDERMINT_HEADER_TYPE_URL.to_string(),
                value: base64::decode(self.0[field].as_str().unwrap()).unwrap(),
            }
        }

        fn header_with_keys(&self) -> Result<Any, String> {
            with_key_sets(
                &self.any("header"),
                &self.0["commit"]["signed_header"]["commit"],
                &self.0["consensus_params"]["hashed_params"],
                self.0["validators"]["validators"].as_array().unwrap(),
                self.0["trusted_validators"]["validators"]
                    .as_array()
                    .unwrap(),
            )
        }

        /// The key of the validator that has a composite one.
        fn composite_key(&mut self) -> &mut Value {
            self.0["validators"]["validators"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .map(|v| &mut v["pub_key"])
                .find(|k| k["type"] == "cometbft/PubKeyComposite")
                .unwrap()
        }
    }

    #[test]
    fn same_header_as_ibc_go() {
        let mut fixture = Fixture::load();
        assert_eq!(heights(&fixture.any("header")), Ok((11, 9)));
        assert_eq!(
            fixture.header_with_keys(),
            Ok(fixture.any("header_with_keys"))
        );

        // The RPC orders validators by voting power, but nothing relies on it.
        fixture.0["validators"]["validators"]
            .as_array_mut()
            .unwrap()
            .reverse();
        assert_eq!(
            fixture.header_with_keys(),
            Ok(fixture.any("header_with_keys"))
        );
    }

    /// Hermes' own types read the header with the first keys, and drop the rest.
    #[test]
    fn first_keys_stay_readable() {
        use crate::clients::ics07_tendermint::header::Header;

        let fixture = Fixture::load();
        let header = Header::try_from(fixture.any("header")).unwrap();
        let with_keys = Header::try_from(fixture.any("header_with_keys")).unwrap();
        assert_eq!(header, with_keys);
    }

    #[test]
    fn refuses_results_that_do_not_belong_to_the_header() {
        let refuses = |change: fn(&mut Fixture), reason: &str| {
            let mut fixture = Fixture::load();
            change(&mut fixture);
            let error = fixture.header_with_keys().unwrap_err();
            assert!(error.contains(reason), "{error}");
        };

        refuses(
            |f| {
                f.0["commit"]["signed_header"]["commit"]["block_id"]["hash"] =
                    json!("00".repeat(32))
            },
            "another block",
        );
        refuses(
            |f| f.0["consensus_params"]["hashed_params"]["block_max_gas"] = json!("1"),
            "consensus hash",
        );
        refuses(
            |f| f.composite_key()["value"]["keys"][1]["status"] = json!("announced"),
            "key set hash",
        );
        refuses(
            |f| *f.composite_key() = f.composite_key()["value"]["keys"][0]["key"].clone(),
            "key set hash",
        );
        refuses(
            |f| f.composite_key()["value"]["keys"][1]["status"] = json!("unknown"),
            "invalid validator",
        );
        refuses(
            |f| {
                f.0["validators"]["validators"]
                    .as_array_mut()
                    .unwrap()
                    .truncate(2)
            },
            "whole keys of 2 validators for a set of 3",
        );
        refuses(
            |f| f.0["trusted_validators"]["validators"][0]["address"] = json!("00".repeat(20)),
            "no whole key",
        );
    }

    #[test]
    fn tells_when_key_sets_are_used() {
        let fixture = Fixture::load();
        assert_eq!(requires_key_sets(&fixture.any("consensus_state")), Ok(true));
        let without = ibc_proto::ibc::lightclients::tendermint::v1::ConsensusState::decode(
            fixture.any("consensus_state").value.as_slice(),
        )
        .unwrap();
        let without = Any {
            value: without.encode_to_vec(),
            ..Default::default()
        };
        assert_eq!(requires_key_sets(&without), Ok(false));

        let params = &fixture.0["consensus_params"]["hashed_params"];
        assert_eq!(commits_to_key_set(params), Ok(true));
        // A chain without the feature, and a node that does not know it.
        let params = json!({"block_max_bytes": "4194304", "block_max_gas": "-1"});
        assert_eq!(commits_to_key_set(&params), Ok(false));
        assert_eq!(commits_to_key_set(&Value::Null), Ok(false));
    }
}
