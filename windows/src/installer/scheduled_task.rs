//! Shared Task Scheduler operations. Each task owns its XML and logon type.
use crate::profile::Result;
use windows::{
    core::BSTR,
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::{Com::*, TaskScheduler::*, Variant::VARIANT},
    },
};

/// BUILTIN\Users: the task runs once in every interactive session, as the signed-in user.
pub(super) const USERS: &str = "S-1-5-32-545";

pub(super) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}
pub(super) fn element(xml: &str, name: &str) -> Option<String> {
    let open = format!("<{name}>");
    let start = xml.find(&open)? + open.len();
    let end = start + xml[start..].find(&format!("</{name}>"))?;
    Some(unescape(xml[start..end].trim()))
}

struct Com(bool);
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: A successful CoInitializeEx on this thread owns one matching release.
            unsafe { CoUninitialize() };
        }
    }
}

fn root() -> Result<(Com, ITaskFolder)> {
    // SAFETY: The caller drops the folder before the apartment guard on the same thread.
    unsafe {
        let result = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if result != RPC_E_CHANGED_MODE {
            result.ok()?;
        }
        let com = Com(result.is_ok());
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let empty = VARIANT::default();
        service.Connect(&empty, &empty, &empty, &empty)?;
        Ok((com, service.GetFolder(&BSTR::from("\\"))?))
    }
}

fn missing(error: &windows::core::Error) -> bool {
    // ERROR_FILE_NOT_FOUND or ERROR_PATH_NOT_FOUND as HRESULTs.
    matches!(error.code().0 as u32, 0x80070002 | 0x80070003)
}

pub(super) fn delete(path: &str) -> Result<()> {
    let (_com, folder) = root()?;
    // SAFETY: The apartment, folder and task name remain live for this call.
    match unsafe { folder.DeleteTask(&BSTR::from(path), 0) } {
        Err(error) if !missing(&error) => Err(error.into()),
        _ => Ok(()),
    }
}

pub(super) struct ScheduledTask {
    pub path: &'static str,
    pub logon: TASK_LOGON_TYPE,
}

impl ScheduledTask {
    pub fn read(&self) -> Result<Option<String>> {
        let (_com, folder) = root()?;
        // SAFETY: Both COM interfaces are used only in their originating apartment.
        unsafe {
            match folder.GetTask(&BSTR::from(self.path)) {
                Ok(task) => Ok(Some(task.Xml()?.to_string())),
                Err(error) if missing(&error) => Ok(None),
                Err(error) => Err(error.into()),
            }
        }
    }

    pub fn remove(&self) -> Result<()> {
        delete(self.path)
    }

    pub fn register(&self, xml: &str) -> Result<()> {
        self.submit(xml, TASK_CREATE_OR_UPDATE)
    }

    #[cfg(test)]
    pub fn validate(&self, xml: &str) -> Result<()> {
        self.submit(xml, TASK_VALIDATE_ONLY)
    }

    fn submit(&self, xml: &str, mode: TASK_CREATION) -> Result<()> {
        let (_com, folder) = root()?;
        let empty = VARIANT::default();
        // SAFETY: The caller owns all input strings and variants through the synchronous call.
        let result = unsafe {
            folder.RegisterTask(
                &BSTR::from(self.path),
                &BSTR::from(xml),
                mode.0,
                &empty,
                &empty,
                self.logon,
                &empty,
            )
        };
        match result {
            Ok(_) => Ok(()),
            // Validation succeeds without returning a registered task.
            Err(error) if mode == TASK_VALIDATE_ONLY && error.code().is_ok() => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    pub fn restore(&self, saved: Option<&str>) -> Result<()> {
        match saved {
            Some(xml) => self.register(xml)?,
            None => self.remove()?,
        }
        if self.read()?.is_some() != saved.is_some() {
            return Err("排程回復校驗失敗。".into());
        }
        Ok(())
    }
}
