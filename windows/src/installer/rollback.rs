//! The order in which a failed install takes back our registration and Windows input list entries.
use crate::{
    profile::Result,
    registry_snapshot::{self, Saved, Tree},
};

/// Index of the Windows input list in `locations()`; our registration and enabled state come before it.
pub(super) const LIST: usize = 6;
pub(super) fn all(saved: &[Saved], restore: fn(&Saved) -> Result<()>) -> Vec<String> {
    let failed = |saved: &Saved| {
        restore(saved)
            .err()
            .map(|error| format!("{}：{error}", saved.location.path))
    };
    saved.iter().filter_map(failed).collect()
}
/// Puts our input list entries back, and says whether the registration and list may then be restored exactly.
/// With nothing of ours listed before, the added entry goes while still registered, so a language added only
/// for it goes too. Otherwise the earlier registration returns beside the current one and the earlier entries
/// are listed again before anything goes: when that fails, the entry that works stays registered and listed.
pub(super) fn entries(
    fresh: bool,
    register: impl FnOnce() -> Vec<String>,
    list: impl FnOnce() -> Result<()>,
) -> (Vec<String>, bool) {
    let mut failures = if fresh { Vec::new() } else { register() };
    if failures.is_empty() {
        failures.extend(list().err().map(|error| format!("輸入法清單：{error}")));
    }
    let exact = fresh || failures.is_empty();
    (failures, exact)
}
/// Brings back everything saved without removing what was added since.
pub(super) fn keeping_added(saved: &Saved) -> Result<()> {
    let mut merged = saved.clone();
    let Some(tree) = &mut merged.tree else {
        return Ok(());
    };
    if let Some(current) = registry_snapshot::capture(saved.location.clone())?.tree {
        fill(tree, current);
    }
    registry_snapshot::restore(&merged)
}

/// Adds to `tree` what only `other` has.
fn fill(tree: &mut Tree, other: Tree) {
    for (name, value) in other.values {
        tree.values.entry(name).or_insert(value);
    }
    for (name, child) in other.children {
        match tree.children.get_mut(&name) {
            Some(own) => fill(own, child),
            None => {
                tree.children.insert(name, child);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry_snapshot::Value;

    /// An update replaced a lone Eten entry by Standard, then failed: rollback leaves a listed, registered entry.
    #[test]
    fn failed_rollback_steps_never_leave_an_unregistered_entry() {
        for (registers, lists) in [(true, true), (true, false), (false, true)] {
            let registered = std::cell::RefCell::new(vec!["standard"]);
            let mut listed = vec!["standard"];
            let (failures, exact) = entries(
                false,
                || {
                    if !registers {
                        return vec!["injected".into()];
                    }
                    registered.borrow_mut().push("eten");
                    Vec::new()
                },
                || {
                    if !lists {
                        return Err("injected".into());
                    }
                    assert!(registered.borrow().contains(&"eten"));
                    listed = vec!["eten"];
                    Ok(())
                },
            );
            if exact {
                *registered.borrow_mut() = vec!["eten"];
            }
            assert_eq!(failures.is_empty(), registers && lists);
            assert_eq!(
                listed,
                [if registers && lists {
                    "eten"
                } else {
                    "standard"
                }]
            );
            assert!(registered.borrow().contains(&listed[0]));
        }
    }

    #[test]
    fn earlier_registration_returns_beside_the_added_profile() {
        let key = |value: u8, children: &[(&str, Tree)]| Tree {
            values: [(
                "name".into(),
                Value {
                    kind: 1,
                    bytes: vec![value],
                },
            )]
            .into(),
            children: children
                .iter()
                .map(|(name, tree)| (name.to_string(), tree.clone()))
                .collect(),
            security: Vec::new(),
        };
        let mut saved = key(1, &[("profiles", key(1, &[("eten", key(1, &[]))]))]);
        fill(
            &mut saved,
            key(2, &[("profiles", key(2, &[("standard", key(2, &[]))]))]),
        );
        let both = [("eten", key(1, &[])), ("standard", key(2, &[]))];
        assert_eq!(saved, key(1, &[("profiles", key(1, &both))]));
    }
}
