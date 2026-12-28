//! Headers of a chain with a validator that has an ML-DSA-65 key only, from a block
//! that CometBFT v0.40.0 made and checked. See `third_party/README.md`.

use ibc_proto::google::protobuf::Any;
use ibc_relayer_types::clients::ics07_tendermint::header::Header;
use ibc_relayer_types::Height;
use serde_json::Value;
use tendermint::block::{signed_header::SignedHeader, CommitSig};
use tendermint::{validator, PublicKey, Signature};
use tendermint_light_client_verifier::{
    errors::VerificationErrorDetail, types::UntrustedBlockState, ProdVerifier, Verdict,
};

fn load() -> (SignedHeader, validator::Set) {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../third_party/tendermint/tests/support/mldsa65/fixture.json"
    ))
    .unwrap();
    let block = &fixture["light_block"];
    (
        serde_json::from_value(block["signed_header"].clone()).unwrap(),
        serde_json::from_value(block["validator_set"].clone()).unwrap(),
    )
}

fn verify(signed_header: &SignedHeader, validators: &validator::Set) -> Verdict {
    ProdVerifier::default().verify_commit(&UntrustedBlockState {
        signed_header,
        validators,
        next_validators: None,
    })
}

#[test]
fn verifies_and_encodes_mldsa65_validators() {
    let (signed_header, validators) = load();
    assert_eq!(verify(&signed_header, &validators), Verdict::Success);

    let header = Header {
        signed_header,
        validator_set: validators.clone(),
        trusted_height: Height::new(0, 1).unwrap(),
        trusted_validator_set: validators,
    };
    let decoded = Header::try_from(Any::from(header.clone())).unwrap();
    assert_eq!(decoded, header);
}

#[test]
fn rejects_a_wrong_mldsa65_signature() {
    let (mut signed_header, validators) = load();
    let address = validators
        .validators()
        .iter()
        .find(|v| matches!(v.pub_key, PublicKey::MlDsa65(_)))
        .unwrap()
        .address;
    let signature = signed_header
        .commit
        .signatures
        .iter_mut()
        .find_map(|sig| match sig {
            CommitSig::BlockIdFlagCommit {
                validator_address,
                signature,
                ..
            } if *validator_address == address => signature.as_mut(),
            _ => None,
        })
        .unwrap();
    let mut bytes = signature.clone().into_bytes();
    bytes[0] ^= 1;
    *signature = Signature::try_from(bytes).unwrap();

    match verify(&signed_header, &validators) {
        Verdict::Invalid(VerificationErrorDetail::InvalidSignature(e)) => {
            assert_eq!(e.validator.address, address)
        }
        other => panic!("expected an invalid signature, got {other:?}"),
    }
}
