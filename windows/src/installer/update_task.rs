//! Runs the short-lived update check through Task Scheduler, so the resident core stays offline.
//! The settings program reads the user's on/off choice and exits at once when it is off.
use super::scheduled_task::{element, escape, ScheduledTask, USERS};
use std::path::Path;
use windows::Win32::System::TaskScheduler::TASK_LOGON_GROUP;

pub const PATH: &str = "\\FeatherkeyUpdateCheck";
pub(super) const TASK: ScheduledTask = ScheduledTask {
    path: PATH,
    logon: TASK_LOGON_GROUP,
};
const ARGUMENT: &str = "--check-update";
/// Two minutes after sign-in, then every 4 hours; a run missed while asleep starts when the
/// machine is available again. The UI throttles stable-channel checks to 24 hours and checks
/// nightly more frequently. The time limit covers a card left on screen.
pub fn definition(ui: &Path) -> String {
    let command = escape(&ui.to_string_lossy());
    let directory = escape(&ui.parent().unwrap_or(ui).to_string_lossy());
    format!(
        r#"<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Author>輕羽注音</Author><Description>檢查輕羽注音是否有新版本。</Description><URI>{PATH}</URI></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><Delay>PT2M</Delay><Repetition><Interval>PT4H</Interval><StopAtDurationEnd>false</StopAtDurationEnd></Repetition></LogonTrigger></Triggers>
  <Principals><Principal id="Users"><GroupId>{USERS}</GroupId><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>true</RunOnlyIfNetworkAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>true</Hidden>
    <ExecutionTimeLimit>PT10M</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Users"><Exec><Command>{command}</Command><Arguments>{ARGUMENT}</Arguments><WorkingDirectory>{directory}</WorkingDirectory></Exec></Actions>
</Task>"#
    )
}
/// Compares what Task Scheduler stored (it rewrites the XML) with what this install needs.
pub fn matches(xml: &str, ui: &Path) -> bool {
    element(xml, "Command").as_deref() == Some(&*ui.to_string_lossy())
        && element(xml, "Arguments").as_deref() == Some(ARGUMENT)
        && element(xml, "GroupId").as_deref() == Some(USERS)
        && xml.contains("<LogonTrigger")
        && xml.contains("<Repetition")
        && element(xml, "Interval").as_deref() == Some("PT4H")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn definition_matches_only_this_install() {
        let ui = Path::new(r"C:\Program Files\A&B\versions\new\ui\Featherkey.UI.exe");
        let old = Path::new(r"C:\Program Files\A&B\versions\old\ui\Featherkey.UI.exe");
        let xml = definition(ui);
        assert!(matches(&xml, ui));
        assert!(!matches(&xml, old));
        assert!(!matches(&xml.replace(ARGUMENT, "--setup"), ui));
        assert!(!matches(&xml.replace("Repetition", "Other"), ui));
    }
    #[test]
    fn task_scheduler_accepts_the_definition_without_registering_it() {
        let ui = Path::new(r"C:\Program Files\Featherkey\versions\a\ui\Featherkey.UI.exe");
        TASK.validate(&definition(ui)).unwrap();
    }
}
