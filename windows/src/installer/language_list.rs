//! The user's input languages as Windows keeps them under `Control Panel\International\User
//! Profile`. Featherkey adds and removes only its own TIPs through InstallLayoutOrTip, which
//! appends them (and the language when missing); it never rewrites the rest of the list.
use super::*;
use crate::registry_snapshot::{self, Tree};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Language {
    pub tag: String,
    pub tips: Vec<String>,
}

/// If `tip` belongs to Featherkey's text service, returns its uppercased `{GUID}` profile id.
pub fn profile_guid(tip: &str) -> Option<String> {
    let upper = tip.to_uppercase();
    let prefix = format!("0404:{SERVICE}");
    let rest = upper.strip_prefix(&prefix)?;
    (!rest.is_empty()).then(|| rest.to_owned())
}

pub fn is_ours(tip: &str) -> bool {
    profile_guid(tip).is_some()
}

/// Deduplicated profile GUIDs of Featherkey currently in the user's Windows input list.
pub fn our_profiles(languages: &[Language]) -> Vec<String> {
    let mut out = Vec::new();
    for guid in languages
        .iter()
        .flat_map(|l| &l.tips)
        .filter_map(|t| profile_guid(t))
    {
        if !out.iter().any(|existing: &String| existing.eq_ignore_ascii_case(&guid)) {
            out.push(guid);
        }
    }
    out
}

/// A language whose only input methods are Featherkey's: removing them makes Windows drop the
/// language itself.
pub fn sole_language(languages: &[Language]) -> Option<&str> {
    languages
        .iter()
        .find(|l| !l.tips.is_empty() && l.tips.iter().all(|t| is_ours(t)))
        .map(|l| l.tag.as_str())
}

pub fn read() -> Result<Vec<Language>> {
    let saved = registry_snapshot::capture(transaction::locations()[6].clone())?;
    Ok(saved.tree.as_ref().map_or_else(Vec::new, parse))
}

/// `Languages` (REG_MULTI_SZ) orders the tags; each tag's subkey names its input methods as
/// values such as `0404:{CLSID}{profile}` or `0409:00000409`.
fn parse(tree: &Tree) -> Vec<Language> {
    let order = tree
        .values
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("Languages"));
    let tags: Vec<String> = order.map_or_else(Vec::new, |(_, value)| {
        let units: Vec<u16> = value
            .bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        units
            .split(|&unit| unit == 0)
            .filter(|tag| !tag.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    });
    tags.into_iter()
        .map(|tag| {
            let tips = tree
                .children
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&tag))
                .map_or_else(Vec::new, |(_, key)| {
                    key.values
                        .keys()
                        .filter(|name| name.contains(':'))
                        .cloned()
                        .collect()
                });
            Language { tag, tips }
        })
        .collect()
}

/// The profiles in `guids` that `list` does not have.
pub(super) fn absent_from(list: &[String], guids: &[String]) -> Vec<String> {
    guids
        .iter()
        .filter(|guid| !list.iter().any(|g| g.eq_ignore_ascii_case(guid)))
        .cloned()
        .collect()
}

/// Puts our entries back to `saved`. What was added since goes only once Windows lists the earlier
/// entries again, so a failure leaves the working entry in place.
pub(super) fn restore(
    saved: &[String],
    read: &mut dyn FnMut() -> Result<Vec<String>>,
    install: &mut dyn FnMut(&[String], bool) -> Result<()>,
) -> Result<()> {
    let current = read()?;
    let missing = absent_from(&current, saved);
    if !missing.is_empty() {
        install(&missing, false)?;
        if !absent_from(&read()?, saved).is_empty() {
            return Err("原輸入法未能加回，保留目前的輸入法。".into());
        }
    }
    let added = absent_from(saved, &current);
    if added.is_empty() {
        return Ok(());
    }
    install(&added, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::installation::{ETEN, STANDARD};
    use crate::registry_snapshot::Value;

    fn tip(guid: &str) -> String {
        format!("0404:{SERVICE}{guid}")
    }

    fn key(names: &[&str]) -> Tree {
        Tree {
            values: names
                .iter()
                .map(|n| (n.to_string(), Value { kind: 4, bytes: vec![1, 0, 0, 0] }))
                .collect(),
            children: Default::default(),
            security: Vec::new(),
        }
    }

    #[test]
    fn the_registry_list_is_read_in_order_with_only_input_methods() {
        let mut root = key(&[]);
        let tags: Vec<u8> = "en-US\0zh-Hant-TW\0\0"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        root.values.insert("Languages".into(), Value { kind: 7, bytes: tags });
        let standard = tip(STANDARD);
        root.children.insert("zh-Hant-TW".into(), key(&["CachedLanguageName", &standard]));
        root.children.insert("en-US".into(), key(&["CachedLanguageName", "0409:00000409"]));
        root.children.insert("fr-FR".into(), key(&["040C:0000040C"]));
        let languages = parse(&root);
        assert_eq!(
            languages.iter().map(|l| l.tag.as_str()).collect::<Vec<_>>(),
            ["en-US", "zh-Hant-TW"]
        );
        assert_eq!(languages[1].tips, [standard]);
        assert_eq!(our_profiles(&languages), [STANDARD]);
    }

    #[test]
    fn only_a_language_left_without_other_input_blocks_removal() {
        let mut languages = vec![
            Language { tag: "en-US".into(), tips: vec!["0409:00000409".into()] },
            Language {
                tag: "zh-Hant-TW".into(),
                tips: vec![tip(STANDARD), "0404:OTHER".into(), tip(ETEN)],
            },
        ];
        assert_eq!(our_profiles(&languages), [STANDARD, ETEN]);
        assert_eq!(sole_language(&languages), None);
        languages[1].tips.retain(|t| is_ours(t));
        assert_eq!(sole_language(&languages), Some("zh-Hant-TW"));
        languages[1].tips.clear();
        assert_eq!(sole_language(&languages), None);
    }

    /// Restores `saved` from a list holding `start`; `works` is whether Windows takes added entries.
    fn restored(saved: &[&str], start: &[&str], works: Result<bool>) -> (bool, Vec<String>) {
        let own = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let list = std::cell::RefCell::new(own(start));
        let result = restore(&own(saved), &mut || Ok(list.borrow().clone()), &mut |guids, remove| {
            if remove {
                list.borrow_mut().retain(|g| !guids.contains(g));
                assert!(saved.is_empty() || !list.borrow().is_empty(), "the list went empty midway");
            } else if *works.as_ref().map_err(|e| e.to_string())? {
                list.borrow_mut().extend_from_slice(guids);
            }
            Ok(())
        });
        (result.is_ok(), list.into_inner())
    }

    #[test]
    fn rollback_drops_the_added_entry_only_after_the_earlier_one_is_back() {
        assert_eq!(restored(&[ETEN], &[STANDARD], Ok(true)), (true, vec![ETEN.into()]));
        assert_eq!(restored(&[], &[STANDARD], Ok(true)), (true, vec![]));
        assert_eq!(restored(&[STANDARD], &[STANDARD], Ok(true)), (true, vec![STANDARD.into()]));
        for failure in [Ok(false), Err("injected".into())] {
            assert_eq!(restored(&[ETEN], &[STANDARD], failure), (false, vec![STANDARD.into()]));
        }
        let unread = restore(&[ETEN.into()], &mut || Err("injected".into()), &mut |_, _| panic!("changed an unread list"));
        assert!(unread.is_err());
    }
}
