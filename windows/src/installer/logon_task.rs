//! Starts the resident core at sign-in through Task Scheduler. A logon trigger fires before
//! Explorer's delayed Run entries, so the first key after sign-in rarely waits for a cold core.
use super::scheduled_task::{element, escape, ScheduledTask, USERS};
use std::path::Path;
use windows::Win32::System::TaskScheduler::TASK_LOGON_GROUP;

pub const PATH: &str = "\\FeatherkeyCore";
pub(super) const TASK: ScheduledTask = ScheduledTask {
    path: PATH,
    logon: TASK_LOGON_GROUP,
};
/// Normal priority (Task Scheduler defaults to below normal) and no time limit (the default
/// stops tasks after 72 hours); parallel instances so each signed-in user gets a core.
pub fn definition(core: &Path) -> String {
    let command = escape(&core.to_string_lossy());
    let directory = escape(&core.parent().unwrap_or(core).to_string_lossy());
    format!(
        r#"<Task version="1.3" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Author>輕羽注音</Author><Description>登入後預載輕羽注音常駐核心。</Description><URI>{PATH}</URI></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger></Triggers>
  <Principals><Principal id="Users"><GroupId>{USERS}</GroupId><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>true</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Users"><Exec><Command>{command}</Command><Arguments>--serve</Arguments><WorkingDirectory>{directory}</WorkingDirectory></Exec></Actions>
</Task>"#
    )
}
/// Compares what Task Scheduler stored (it rewrites the XML) with what this install needs.
pub fn matches(xml: &str, core: &Path) -> bool {
    element(xml, "Command").as_deref() == Some(&*core.to_string_lossy())
        && element(xml, "Arguments").as_deref() == Some("--serve")
        && element(xml, "GroupId").as_deref() == Some(USERS)
        && xml.contains("<LogonTrigger")
        && element(xml, "ExecutionTimeLimit").as_deref() == Some("PT0S")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn definition_round_trips_paths_that_need_escaping() {
        let core = Path::new(r"C:\Program Files\A&B <x>\tools\featherkey-core.exe");
        let xml = definition(core);
        assert!(xml.contains("A&amp;B &lt;x&gt;"));
        assert!(matches(&xml, core));
        assert_eq!(
            element(&xml, "WorkingDirectory").as_deref(),
            Some(r"C:\Program Files\A&B <x>\tools")
        );
    }
    #[test]
    fn task_scheduler_accepts_the_definition_without_registering_it() {
        let core = Path::new(r"C:\Program Files\Featherkey\versions\a\tools\featherkey-core.exe");
        TASK.validate(&definition(core)).unwrap();
    }
    #[test]
    fn other_versions_and_edited_tasks_do_not_match() {
        let core = Path::new(r"C:\Program Files\Featherkey\versions\new\tools\featherkey-core.exe");
        let old = Path::new(r"C:\Program Files\Featherkey\versions\old\tools\featherkey-core.exe");
        assert!(!matches(&definition(old), core));
        let limited = definition(core).replace("PT0S", "PT72H");
        assert!(!matches(&limited, core));
        let single = definition(core).replace(USERS, "S-1-5-21-1-2-3-1001");
        assert!(!matches(&single, core));
    }
}
