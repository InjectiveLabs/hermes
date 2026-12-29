//! Client updates for source chains whose validators sign with several keys.
//!
//! The headers are built and, unless the source is trusted, verified the usual
//! way, with the first key of each validator. If the client on the destination
//! is to verify the other keys too, they are added here with their signatures.
//! See `docs/composite-keys.md`.

use anyhow::{bail, ensure, Context, Result};
use ibc_proto::google::protobuf::Any;
use ibc_relayer_types::clients::ics07_tendermint::key_sets::{
    commits_to_key_set, heights, requires_key_sets, with_key_sets,
};
use ibc_relayer_types::core::ics02_client::msgs::update_client::MsgUpdateClient;
use ibc_relayer_types::core::ics24_host::identifier::ClientId;
use ibc_relayer_types::Height;
use prost::Message;
use serde_json::{json, Value};
use tendermint_rpc::HttpClient;
use tracing::debug;

use super::{ForeignClient, ForeignClientError};
use crate::chain::cosmos::{config::CosmosSdkConfig, query::abci_query};
use crate::chain::handle::ChainHandle;
use crate::chain::requests::QueryHeight;
use crate::config::ChainConfig;
use crate::util::block_on;

/// The most bytes of a response that are read. A validator with an Ed25519 and
/// an ML-DSA-65 key takes less than 10 KiB.
const MAX_RESPONSE: usize = 16 * 1024 * 1024;

impl<DstChain: ChainHandle, SrcChain: ChainHandle> ForeignClient<DstChain, SrcChain> {
    /// Add the whole keys of the source validators to the headers, if the
    /// destination wants them and the source has them.
    pub(super) fn add_key_sets(
        &self,
        trusted: Height,
        msgs: &mut [MsgUpdateClient],
    ) -> Result<(), ForeignClientError> {
        let failure = |description| {
            ForeignClientError::key_sets(self.id.clone(), self.dst_chain.id(), description)
        };
        let (ChainConfig::CosmosSdk(dst), ChainConfig::CosmosSdk(src)) = (
            self.dst_chain
                .config()
                .map_err(|e| failure(e.to_string()))?,
            self.src_chain
                .config()
                .map_err(|e| failure(e.to_string()))?,
        ) else {
            return Ok(());
        };

        block_on(add_key_sets(&src, &dst, &self.id, trusted, msgs))
            .map_err(|e| failure(format!("{e:#}")))
    }
}

async fn add_key_sets(
    src: &CosmosSdkConfig,
    dst: &CosmosSdkConfig,
    client: &ClientId,
    trusted: Height,
    msgs: &mut [MsgUpdateClient],
) -> Result<()> {
    if !client.as_str().starts_with("07-tendermint-")
        || !(dst.composite_keys || client_requires_key_sets(dst, client, trusted).await?)
    {
        return Ok(());
    }

    let rpc = Rpc::new(src)?;
    for msg in msgs {
        let (height, trusted) = heights(&msg.header).map_err(anyhow::Error::msg)?;
        let params = rpc.consensus_params(height).await?;
        if !commits_to_key_set(&params["hashed_params"]).map_err(anyhow::Error::msg)? {
            debug!("header at height {height} commits to no key set");
            continue;
        }

        let commit = rpc.commit(height).await?;
        msg.header = with_key_sets(
            &msg.header,
            &commit["signed_header"]["commit"],
            &params["hashed_params"],
            &rpc.validators(height).await?,
            &rpc.validators(trusted + 1).await?,
        )
        .map_err(anyhow::Error::msg)
        .with_context(|| format!("header at height {height}"))?;
    }
    Ok(())
}

/// Whether the client verifies from a consensus state that has a key set hash.
/// Once it has one, it refuses headers without whole keys. The answer only
/// decides what to send: the client checks its own state.
async fn client_requires_key_sets(
    dst: &CosmosSdkConfig,
    client: &ClientId,
    trusted: Height,
) -> Result<bool> {
    let rpc = HttpClient::builder(dst.rpc_addr.clone().try_into()?)
        .timeout(dst.rpc_timeout)
        .build()?;
    let response = abci_query(
        &rpc,
        &dst.rpc_addr,
        format!("/store/{}/key", dst.store_prefix),
        format!("clients/{client}/consensusStates/{trusted}"),
        QueryHeight::Latest.into(),
        false,
    )
    .await
    .context("querying the trusted consensus state")?;
    if response.value.is_empty() {
        return Ok(false);
    }

    let state = Any::decode(response.value.as_slice()).context("decoding a consensus state")?;
    requires_key_sets(&state).map_err(anyhow::Error::msg)
}

/// The RPC of the source chain, asked for whole keys. tendermint-rs drops them.
struct Rpc {
    client: reqwest::Client,
    addr: String,
}

impl Rpc {
    fn new(config: &CosmosSdkConfig) -> Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(config.rpc_timeout)
                .build()?,
            addr: config.rpc_addr.to_string(),
        })
    }

    async fn call(&self, method: &str, mut params: Value) -> Result<Value> {
        params["multi_key"] = json!(true);
        let mut response = self
            .client
            .post(&self.addr)
            .json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
            .send()
            .await?;
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            ensure!(
                body.len() + chunk.len() <= MAX_RESPONSE,
                "response to {method} is too large"
            );
            body.extend_from_slice(&chunk);
        }
        let mut reply: Value = serde_json::from_slice(&body)
            .with_context(|| format!("response to {method} is not JSON"))?;
        ensure!(
            reply["error"].is_null(),
            "{method} failed: {}",
            reply["error"]
        );
        ensure!(reply["result"].is_object(), "{method} returned no result");
        Ok(reply["result"].take())
    }

    async fn consensus_params(&self, height: u64) -> Result<Value> {
        self.call("consensus_params", json!({"height": height.to_string()}))
            .await
    }

    async fn commit(&self, height: u64) -> Result<Value> {
        self.call("commit", json!({"height": height.to_string()}))
            .await
    }

    async fn validators(&self, height: u64) -> Result<Vec<Value>> {
        let mut validators = Vec::new();
        for page in 1..=100 {
            let mut result = self
                .call(
                    "validators",
                    json!({"height": height.to_string(), "page": page.to_string(), "per_page": "100"}),
                )
                .await?;
            let total: usize = result["total"]
                .as_str()
                .context("validators without a total")?
                .parse()?;
            let entries = result["validators"]
                .as_array_mut()
                .context("missing validators")?;
            ensure!(!entries.is_empty(), "empty page of validators");
            validators.append(entries);
            if validators.len() >= total {
                return Ok(validators);
            }
        }
        bail!("too many validators")
    }
}

#[cfg(test)]
mod tests {
    use crate::config::ChainConfig;

    #[test]
    fn composite_keys_are_off_by_default() {
        let mut config = crate::config::load(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/config/fixtures/relayer_conf_example.toml"
        ))
        .unwrap();
        let ChainConfig::CosmosSdk(chain) = &mut config.chains[0] else {
            panic!("expected a Cosmos SDK chain");
        };
        assert!(!chain.composite_keys);

        chain.composite_keys = true;
        let text = toml::to_string(&config.chains[0]).unwrap();
        assert_eq!(
            toml::from_str::<ChainConfig>(&text).unwrap(),
            config.chains[0]
        );
    }
}
