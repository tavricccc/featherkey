//! Machine installation state for the single Standard Zhuyin TSF profile.
use crate::{
    profile::Result,
    registry_snapshot::{self, Location},
};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
use windows::{core::GUID, Win32::System::Registry::*};

pub(crate) const TIP_VERSION: &str = "tip-version.txt";

/// The version folder the installer last published for loaded TSF instances and resident cores.
pub(crate) fn published_version(versions: &std::path::Path) -> Option<std::path::PathBuf> {
    let value = std::fs::read_to_string(versions.parent()?.join(TIP_VERSION)).ok()?;
    let mut parts = std::path::Path::new(&value).components();
    match (parts.next(), parts.next()) {
        (Some(std::path::Component::Normal(version)), None) => Some(versions.join(version)),
        _ => None,
    }
}

/// The Standard Zhuyin TSF profile GUID (kept across upgrades).
pub const PROFILE: GUID = GUID::from_u128(0xac59a613f8134dadba97d221a87a6ace);
pub const STANDARD: &str = "{AC59A613-F813-4DAD-BA97-D221A87A6ACE}";
/// Retired Eten TSF profile GUID, kept only for tests and upgrade cleanup verification.
#[cfg(test)]
pub const ETEN: &str = "{338145B4-047A-4564-A0DE-223DC22C1AE1}";

pub fn user_sid() -> Result<String> {
    Ok(crate::broker::user_sid()?)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Installed {
    pub version: String,
}

pub fn load(target: &Path) -> Result<Option<Installed>> {
    let path = target.join("installed.json");
    if !path.try_exists()? {
        return Ok(None);
    }
    let value: Installed = serde_json::from_slice(&fs::read(path)?)?;
    let mut components = Path::new(&value.version).components();
    if !matches!(components.next(), Some(std::path::Component::Normal(_)))
        || components.next().is_some()
    {
        return Err("已安裝配置紀錄有誤，請先修復安裝。".into());
    }
    Ok(Some(value))
}

/// Formats one or more profile GUIDs for `InstallLayoutOrTip`.
pub fn tips(guids: &[String]) -> String {
    guids
        .iter()
        .map(|guid| format!("0x0404:{}{guid}", crate::installer::SERVICE))
        .collect::<Vec<_>>()
        .join(";")
}

/// All TSF profile GUID subkeys currently registered for this TIP in HKLM (`view`).
pub fn registered_profiles(view: REG_SAM_FLAGS) -> Result<Vec<String>> {
    let saved = registry_snapshot::capture(Location::tree(
        false,
        view,
        format!(
            "SOFTWARE\\Microsoft\\CTF\\TIP\\{}\\LanguageProfile\\0x00000404",
            crate::installer::SERVICE
        ),
    ))?;
    Ok(saved.tree.map_or_else(Vec::new, |tree| {
        tree.children.keys().map(|key| key.to_uppercase()).collect()
    }))
}

/// True iff only the Standard Zhuyin profile is registered in `view` (no retired profiles left).
pub fn registered_only_standard(view: REG_SAM_FLAGS) -> Result<bool> {
    let profiles = registered_profiles(view)?;
    Ok(profiles.len() == 1 && profiles[0].eq_ignore_ascii_case(STANDARD))
}

/// Whether an install or upgrade should leave Standard Zhuyin in the user's Windows input list.
/// - Fresh install: always adds Standard.
/// - Upgrade: keeps Standard if any Featherkey entry (Standard, Eten, etc.) was listed;
///   leaves the list empty if the user had removed every entry of ours.
pub fn should_list_standard(prior_install: bool, our_listed: &[String]) -> bool {
    !prior_install || !our_listed.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_install_adds_standard_and_upgrade_preserves_presence() {
        assert!(
            should_list_standard(false, &[]),
            "fresh install adds Standard"
        );
        assert!(
            should_list_standard(true, &[STANDARD.into()]),
            "upgrade with Standard keeps it"
        );
        assert!(
            should_list_standard(true, &[ETEN.into()]),
            "upgrade with Eten-only replaces it with Standard"
        );
        assert!(
            should_list_standard(true, &[STANDARD.into(), ETEN.into()]),
            "upgrade with both keeps Standard"
        );
        assert!(
            !should_list_standard(true, &[]),
            "upgrade after user removed every entry of ours does not add one back"
        );
    }

    #[test]
    fn tip_format_uses_existing_standard_guid_and_reads_old_records() {
        assert_eq!(format!("{{{:?}}}", PROFILE), STANDARD);
        assert_eq!(
            tips(&[STANDARD.into()]),
            format!("0x0404:{}{STANDARD}", crate::installer::SERVICE)
        );
        let saved: Installed = serde_json::from_str(r#"{"version":"v1","keyboards":3}"#).unwrap();
        assert_eq!(saved.version, "v1");
    }
}
