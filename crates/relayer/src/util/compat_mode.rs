use tracing::warn;

use tendermint::Version;

use crate::chain::version::ConsensusVersion;
use crate::config::compat_mode::CompatMode;
use crate::error::Error;

pub fn compat_mode_from_node_version(
    configured_version: &Option<CompatMode>,
    version: Version,
) -> Result<CompatMode, Error> {
    let queried_version = parse_compat_mode_from_node_version(version);

    // This will prioritize the use of the CompatMode specified in Hermes configuration file
    match (configured_version, queried_version) {
        (Some(configured), Ok(queried)) if configured != &queried => {
            warn!(
                "potential `compat_mode` misconfiguration! Configured version '{configured}' does not match chain version '{queried}'. \
                Hermes will use the configured `compat_mode` version '{configured}'. \
                If this configuration is done on purpose this message can be ignored.",
            );

            Ok(*configured)
        }
        (Some(configured), _) => Ok(*configured),
        (_, Ok(queried)) => Ok(queried),
        (_, Err(e)) => Err(Error::invalid_compat_mode(e)),
    }
}

pub fn compat_mode_from_version_specs(
    configured_mode: &Option<CompatMode>,
    version: Option<ConsensusVersion>,
) -> Result<CompatMode, Error> {
    let queried_mode = match version {
        // CometBFT 0.40 and 1.x expose the 0.38 JSON-RPC dialect, including FinalizeBlock events.
        Some(ConsensusVersion::Comet(v)) if is_comet_v038_compatible(&v) => Some(CompatMode::V0_38),
        Some(ConsensusVersion::Tendermint(v) | ConsensusVersion::Comet(v)) => {
            compat_mode_from_semver(v)
        }
        None => None,
    };

    match (configured_mode, queried_mode) {
        (Some(configured), Some(queried)) if configured == &queried => Ok(queried),
        (Some(configured), Some(queried)) => {
            warn!(
                "potential `compat_mode` misconfiguration! Configured version: {configured}, chain version: {queried}. \
                Hermes will use the configured `compat_mode` version `{configured}`. \
                If this configuration is done on purpose this message can be ignored."
            );

            Ok(*configured)
        }
        (Some(configured), None) => {
            warn!(
                "Hermes could not infer the compatibility mode for this chain, \
                and will use the configured `compat_mode` version `{configured}`."
            );

            Ok(*configured)
        }
        (None, Some(queried)) => Ok(queried),
        (None, None) => {
            warn!(
                "Hermes could not infer the compatibility mode for this chain, and no `compat_mode` was configured, \
                and will use the default compatibility mode `0.37`. \
                Please consider configuring the `compat_mode` in the Hermes configuration file."
            );

            Ok(CompatMode::V0_37)
        }
    }
}

fn is_comet_v038_compatible(v: &semver::Version) -> bool {
    (v.major, v.minor) == (0, 40) || v.major == 1
}

fn parse_compat_mode_from_node_version(
    version: Version,
) -> Result<CompatMode, tendermint_rpc::Error> {
    let raw: String = version.clone().into();
    if let Ok(parsed) = semver::Version::parse(raw.trim_start_matches('v')) {
        if is_comet_v038_compatible(&parsed) {
            return Ok(CompatMode::V0_38);
        }
    }
    CompatMode::from_version(version)
}

fn compat_mode_from_semver(v: semver::Version) -> Option<CompatMode> {
    match (v.major, v.minor) {
        (0, 34) => Some(CompatMode::V0_34),
        (0, 37) => Some(CompatMode::V0_37),
        (0, 38) => Some(CompatMode::V0_38),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node_version(s: &str) -> Version {
        serde_json::from_str(&format!("\"{s}\"")).unwrap()
    }

    #[test]
    fn comet_040_uses_038_rpc_dialect_with_override_preserved() {
        let comet = Some(ConsensusVersion::Comet(semver::Version::new(0, 40, 0)));
        assert_eq!(
            compat_mode_from_version_specs(&None, comet.clone()).unwrap(),
            CompatMode::V0_38
        );
        assert_eq!(
            compat_mode_from_version_specs(&Some(CompatMode::V0_37), comet).unwrap(),
            CompatMode::V0_37
        );
    }

    #[test]
    fn comet_1x_uses_038_rpc_dialect_with_override_preserved() {
        for raw in ["1.0.0", "1.0.1", "1.0.1-inj.11"] {
            let comet = Some(ConsensusVersion::Comet(
                semver::Version::parse(raw).unwrap(),
            ));
            assert_eq!(
                compat_mode_from_version_specs(&None, comet.clone()).unwrap(),
                CompatMode::V0_38
            );
            assert_eq!(
                compat_mode_from_version_specs(&Some(CompatMode::V0_37), comet).unwrap(),
                CompatMode::V0_37
            );
        }
    }

    #[test]
    fn node_version_selects_038_for_comet_040_and_1x() {
        for raw in ["0.40.0", "v0.40.1", "1.0.1", "v1.0.1", "1.0.1-inj.11"] {
            assert_eq!(
                compat_mode_from_node_version(&None, node_version(raw)).unwrap(),
                CompatMode::V0_38
            );
            assert_eq!(
                compat_mode_from_node_version(&Some(CompatMode::V0_37), node_version(raw)).unwrap(),
                CompatMode::V0_37
            );
        }
        assert!(compat_mode_from_node_version(&None, node_version("0.39.0")).is_err());
    }
}
