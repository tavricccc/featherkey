use super::*;
#[derive(Clone, Default, PartialEq, Debug)]
struct State {
    dlls: [Option<String>; 2],
    profiles: [u32; 2],
    categories: [u32; 2],
    listed: Vec<String>,
    ui: Option<String>,
    manager: Option<String>,
    apps: Option<String>,
    run: Option<String>,
}
#[derive(Clone, Copy, PartialEq)]
enum Fault {
    Phase(Phase),
    Com(usize),
    Profile(usize),
    Category(usize, u32),
}
struct Fake {
    state: State,
    fail: Option<Fault>,
    restore_fails: bool,
    errors: Vec<String>,
}
impl Effects for Fake {
    type Checkpoint = State;
    fn checkpoint(&mut self) -> Result<State> {
        Ok(self.state.clone())
    }
    fn apply(&mut self, phase: Phase) -> Result<()> {
        match phase {
            Phase::Register => {
                for arch in 0..2 {
                    self.state.dlls[arch] = Some(format!("new{arch}"));
                    if self.fail == Some(Fault::Com(arch)) {
                        return Err("injected after COM write".into());
                    }
                    self.state.profiles[arch] = 1;
                    if self.fail == Some(Fault::Profile(arch)) {
                        return Err("injected during profile registration".into());
                    }
                    for category in 0..4 {
                        self.state.categories[arch] |= 1 << category;
                        if self.fail == Some(Fault::Category(arch, category)) {
                            return Err("injected during category registration".into());
                        }
                    }
                }
            }
            Phase::Profiles => {
                self.state.listed.retain(|s| s != "standard" && s != "eten");
                self.state.listed.push("standard".into());
            }
            Phase::LaunchPaths => {
                self.state.ui = Some("new ui".into());
                self.state.manager = Some("new manager".into());
            }
            Phase::AppEntry => self.state.apps = Some("new app".into()),
            Phase::Login => self.state.run = Some("new core".into()),
            Phase::Validate => {}
        }
        if self.fail == Some(Fault::Phase(phase)) {
            Err("injected partial write".into())
        } else {
            Ok(())
        }
    }
    fn restore(&mut self, old: &State) -> Result<()> {
        if self.restore_fails {
            Err("injected rollback failure".into())
        } else {
            self.state = old.clone();
            Ok(())
        }
    }
    fn failed(&mut self, phase: Option<Phase>, message: &str) -> Result<()> {
        self.errors.push(format!("{phase:?}: {message}"));
        Ok(())
    }
}
#[test]
fn every_failed_phase_restores_first_legacy_and_single_layout_installs() {
    for previous in [None, Some(1), Some(2), Some(3)] {
        let old = State {
            dlls: if previous.is_some() {
                [Some("old64".into()), Some("old32".into())]
            } else {
                [None, None]
            },
            profiles: [previous.unwrap_or(0); 2],
            categories: if previous.is_some() { [15; 2] } else { [0; 2] },
            listed: {
                let mut list = vec!["other one".into(), "other two".into()];
                if previous.unwrap_or(0) & 1 != 0 {
                    list.push("standard".into());
                }
                if previous.unwrap_or(0) & 2 != 0 {
                    list.push("eten".into());
                }
                list
            },
            ui: previous.map(|_| "old ui".into()),
            manager: previous.map(|_| "old manager".into()),
            apps: previous.map(|_| "old app".into()),
            run: previous.map(|_| "old core".into()),
        };
        let mut faults = PHASES.into_iter().map(Fault::Phase).collect::<Vec<_>>();
        for arch in 0..2 {
            faults.push(Fault::Com(arch));
            faults.push(Fault::Profile(arch));
            for category in 0..4 {
                faults.push(Fault::Category(arch, category));
            }
        }
        for fault in faults {
            let mut fake = Fake {
                state: old.clone(),
                fail: Some(fault),
                restore_fails: false,
                errors: Vec::new(),
            };
            assert!(execute(&mut fake).is_err());
            assert_eq!(fake.state, old);
            assert_eq!(fake.errors.len(), 1);
            assert!(fake.errors[0].contains("injected"));
        }
    }
}
#[test]
fn successful_install_changes_only_requested_membership_and_launchers() {
    let listed = ["other one", "other two", "standard", "eten"]
        .map(String::from)
        .to_vec();
    let mut fake = Fake {
        state: State {
            listed,
            ..Default::default()
        },
        fail: None,
        restore_fails: false,
        errors: Vec::new(),
    };
    execute(&mut fake).unwrap();
    assert_eq!(fake.state.profiles, [1; 2]);
    assert_eq!(fake.state.listed, ["other one", "other two", "standard"]);
}
#[test]
fn failed_rollback_reports_incomplete_state_instead_of_success() {
    let mut fake = Fake {
        state: State::default(),
        fail: Some(Fault::Com(0)),
        restore_fails: true,
        errors: Vec::new(),
    };
    let error = execute(&mut fake).unwrap_err().to_string();
    assert!(error.contains("回復仍有失敗"));
    assert_eq!(fake.state.dlls[0].as_deref(), Some("new0"));
    assert!(fake.errors[0].contains("after COM write"));
}
