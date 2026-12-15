//! Keeps the data folder usable by the user's own unelevated programs.
//!
//! What an elevated process creates belongs to Administrators, and in a folder without inheritable
//! entries its access list names only Administrators and SYSTEM. The same user is then refused once
//! unelevated. Elevated runs call `ensure` before they write, which also repairs what earlier
//! versions left behind.
use crate::{profile::Result, wide};
use std::{
    fs::{self, File, OpenOptions},
    io,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};
use windows::{
    core::{BOOL, PCWSTR},
    Win32::{
        Foundation::{LocalFree, HANDLE, HLOCAL},
        Security::{
            Authorization::{
                ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
                SDDL_REVISION_1, SE_FILE_OBJECT,
            },
            EqualSid, GetAce, GetSecurityDescriptorOwner, IsWellKnownSid, SetKernelObjectSecurity,
            WinBuiltinAdministratorsSid, ACCESS_ALLOWED_ACE, ACL, CONTAINER_INHERIT_ACE,
            DACL_SECURITY_INFORMATION, INHERIT_ONLY_ACE, OBJECT_INHERIT_ACE,
            OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
        },
        Storage::FileSystem::{
            GetFileInformationByHandle, GetFinalPathNameByHandleW, BY_HANDLE_FILE_INFORMATION,
            FILE_ALL_ACCESS, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY,
            FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
            FILE_SHARE_WRITE, READ_CONTROL, WRITE_DAC, WRITE_OWNER,
        },
    },
};

/// `ACCESS_ALLOWED_ACE_TYPE`, which the `windows` crate keeps in an otherwise unused module.
const ALLOWED: u8 = 0;

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub repaired: usize,
    /// Entries left as they were because they could not be opened, read or changed.
    pub failed: usize,
}

/// Memory Windows allocated for a security descriptor.
struct Descriptor(PSECURITY_DESCRIPTOR);
impl Drop for Descriptor {
    fn drop(&mut self) {
        let PSECURITY_DESCRIPTOR(memory) = self.0;
        // SAFETY: the pointer came from an API that documents LocalFree and is freed only here.
        let _ = unsafe { LocalFree(Some(HLOCAL(memory))) };
    }
}
impl Descriptor {
    fn parse(sddl: &str) -> Result<Self> {
        let text = wide(sddl);
        let mut raw = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `text` is NUL-terminated and outlives the call; `raw` receives the allocation.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(text.as_ptr()),
                SDDL_REVISION_1,
                &mut raw,
                None,
            )?;
        }
        Ok(Self(raw))
    }
    /// Points into this descriptor.
    fn owner(&self) -> Result<PSID> {
        let mut owner = PSID::default();
        let mut defaulted = BOOL::default();
        // SAFETY: the descriptor is valid and both outputs are writable.
        unsafe { GetSecurityDescriptorOwner(self.0, &mut owner, &mut defaulted)? };
        Ok(owner)
    }
}

/// The owner and access an entry should have: the user and SYSTEM, as the learning store uses.
struct Wanted {
    directory: Descriptor,
    file: Descriptor,
}
impl Wanted {
    fn new(user: &str) -> Result<Self> {
        Ok(Self {
            directory: Descriptor::parse(&format!(
                "O:{user}D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)"
            ))?,
            file: Descriptor::parse(&format!("O:{user}D:P(A;;FA;;;{user})(A;;FA;;;SY)"))?,
        })
    }
}

enum Access {
    Usable,
    Broken,
    /// Owned by neither the user nor Administrators, so not something this app left behind.
    Foreign,
}

/// Creates `folder` if needed and gives the user back every entry an elevated run locked them out
/// of. Working entries, links and files with several names are left alone.
pub fn ensure(folder: &Path) -> Result<Report> {
    fs::create_dir_all(folder)?;
    let wanted = Wanted::new(&crate::installation::user_sid()?)?;
    let mut report = Report::default();
    // Unlike its entries, a root that is or lies behind a link is an error: nothing was checked.
    let root = open(folder, true)?;
    if !restore(&root, folder, true, &wanted, &mut report)? {
        return Err("個人資料夾是連結或擁有者不符，未調整權限。".into());
    }
    visit(folder, &wanted, &mut report);
    Ok(report)
}

/// The caller keeps `folder` open, so it cannot be renamed or replaced meanwhile.
fn visit(folder: &Path, wanted: &Wanted, report: &mut Report) {
    let Ok(entries) = fs::read_dir(folder) else {
        report.failed += 1;
        return;
    };
    for entry in entries {
        let handled = entry.map_err(Into::into).and_then(|entry| {
            let path = entry.path();
            let directory = entry.file_type()?.is_dir();
            let handle = open(&path, directory)?;
            if restore(&handle, &path, directory, wanted, report)? && directory {
                visit(&path, wanted, report);
            }
            Ok::<_, Box<dyn std::error::Error>>(())
        });
        report.failed += usize::from(handled.is_err());
    }
}

/// Opens the entry itself, never what a link points to. A directory handle shares no deletion,
/// which pins the directory and everything above it.
fn open(path: &Path, directory: bool) -> io::Result<File> {
    let rights = READ_CONTROL | WRITE_DAC | WRITE_OWNER | FILE_READ_ATTRIBUTES;
    let sharing = FILE_SHARE_READ | FILE_SHARE_WRITE;
    let (rights, sharing) = if directory {
        (rights | FILE_LIST_DIRECTORY, sharing)
    } else {
        (rights, sharing | FILE_SHARE_DELETE)
    };
    OpenOptions::new()
        .access_mode(rights.0)
        .share_mode(sharing.0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(path)
}

/// Repairs one opened entry. Returns false for entries that must not be touched or entered.
fn restore(
    handle: &File,
    path: &Path,
    directory: bool,
    wanted: &Wanted,
    report: &mut Report,
) -> Result<bool> {
    let raw = HANDLE(handle.as_raw_handle());
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `handle` is open for the whole call and `info` is writable.
    unsafe { GetFileInformationByHandle(raw, &mut info)? };
    let is_directory = info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    // This runs elevated over a tree the user can change: another name of a file, or a folder that
    // just became a link, could belong to something outside it.
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
        || is_directory != directory
        || (!is_directory && info.nNumberOfLinks != 1)
        || !located_at(raw, path)
    {
        return Ok(false);
    }
    let descriptor = if directory {
        &wanted.directory
    } else {
        &wanted.file
    };
    match access(raw, directory, wanted.file.owner()?)? {
        Access::Usable => return Ok(true),
        Access::Foreign => return Ok(false),
        Access::Broken => {}
    }
    // Unlike SetSecurityInfo this changes only the opened entry, not what is below it.
    // SAFETY: the handle has WRITE_DAC and WRITE_OWNER and the descriptor is valid for the call.
    unsafe {
        SetKernelObjectSecurity(
            raw,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            descriptor.0,
        )?;
    }
    report.repaired += 1;
    Ok(true)
}

fn located_at(handle: HANDLE, path: &Path) -> bool {
    let mut buffer = vec![0u16; 32768];
    // SAFETY: the handle is open and the buffer length is passed with it.
    let length = unsafe { GetFinalPathNameByHandleW(handle, &mut buffer, FILE_NAME_NORMALIZED) };
    let length = length as usize;
    if length == 0 || length >= buffer.len() {
        return false;
    }
    let plain = |text: &str| text.trim_start_matches(r"\\?\").to_lowercase();
    plain(&String::from_utf16_lossy(&buffer[..length])) == plain(&path.to_string_lossy())
}

/// Whether `user` owns the entry and has full access to it, and for a directory also to what is
/// created in it.
fn access(handle: HANDLE, directory: bool, user: PSID) -> Result<Access> {
    let mut owner = PSID::default();
    let mut list: *mut ACL = std::ptr::null_mut();
    let mut raw = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the handle has READ_CONTROL. `owner` and `list` point into `raw`, which `_owned`
    // keeps alive to the end of this function, and the caller's descriptor holds `user`.
    unsafe {
        GetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            Some(&mut list),
            None,
            Some(&mut raw),
        )
        .ok()?;
        let _owned = Descriptor(raw);
        let owned = EqualSid(owner, user).is_ok();
        if !owned && !IsWellKnownSid(owner, WinBuiltinAdministratorsSid).as_bool() {
            return Ok(Access::Foreign);
        }
        Ok(if owned && grants(list, user, directory)? {
            Access::Usable
        } else {
            Access::Broken
        })
    }
}

/// # Safety
/// `list` must be null or a valid access list, and `user` a valid SID, both for the whole call.
unsafe fn grants(list: *const ACL, user: PSID, directory: bool) -> Result<bool> {
    if list.is_null() {
        return Ok(false);
    }
    let inherited = (OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE).0 as u8;
    // SAFETY: the caller guarantees `list`; GetAce returns entries inside it, and the entry is read
    // as an allow entry only after its type says so.
    unsafe {
        for index in 0..u32::from((*list).AceCount) {
            let mut entry = std::ptr::null_mut();
            GetAce(list, index, &mut entry)?;
            let entry = entry.cast::<ACCESS_ALLOWED_ACE>();
            let header = (*entry).Header;
            if header.AceType == ALLOWED
                && header.AceFlags & INHERIT_ONLY_ACE.0 as u8 == 0
                && (!directory || header.AceFlags & inherited == inherited)
                && (*entry).Mask & FILE_ALL_ACCESS.0 == FILE_ALL_ACCESS.0
                && EqualSid(PSID((&raw mut (*entry).SidStart).cast()), user).is_ok()
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The settings app calls this first. Run as administrator, what it saves must stay usable without.
#[no_mangle]
pub extern "C" fn sj_prepare_data_folder() {
    let isolated = std::env::var("SHANJIE_TEST_PROFILE").as_deref() == Ok("1");
    if isolated || !crate::broker::elevated() {
        return;
    }
    match ensure(&crate::profile::folder()) {
        Ok(Report { failed: 0, .. }) => {}
        Ok(_) => crate::runtime_log::event("data_access.partial"),
        Err(_) => crate::runtime_log::event("data_access.ensure"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        // The runner's temp path may be a short name; `ensure` compares full ones.
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let folder = temp.join(format!("featherkey-access-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }
    /// READ_CONTROL, WRITE_DAC, WRITE_OWNER and the SYNCHRONIZE every CreateFile asks for: the user
    /// can only change the access back, so the test needs no elevation.
    const LOCKED: &str = "0x1e0000";
    fn set_rights(path: &Path, rights: &str) {
        let user = crate::installation::user_sid().unwrap();
        let sddl = format!("D:P(A;;FA;;;SY)(A;;{rights};;;{user})");
        let descriptor = Descriptor::parse(&sddl).unwrap();
        let handle = open(path, path.is_dir()).unwrap();
        // SAFETY: the handle has WRITE_DAC and the descriptor is valid for the call.
        unsafe {
            SetKernelObjectSecurity(
                HANDLE(handle.as_raw_handle()),
                DACL_SECURITY_INFORMATION,
                descriptor.0,
            )
            .unwrap();
        }
    }
    fn usable(path: &Path) -> bool {
        let directory = path.is_dir();
        let handle = open(path, directory).unwrap();
        let wanted = Wanted::new(&crate::installation::user_sid().unwrap()).unwrap();
        let user = wanted.file.owner().unwrap();
        let found = access(HANDLE(handle.as_raw_handle()), directory, user);
        matches!(found.unwrap(), Access::Usable)
    }

    #[test]
    fn locked_out_settings_and_downloads_become_usable_again() {
        let root = scratch("repair");
        let profile = root.join("profile.ini");
        let linked = root.join("linked.txt");
        fs::write(&profile, "kept").unwrap();
        fs::write(&linked, "").unwrap();
        fs::hard_link(&linked, root.join("other-name.txt")).unwrap();
        set_rights(&profile, LOCKED);
        set_rights(&linked, LOCKED);
        assert_eq!(
            fs::read(&profile).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );

        assert_eq!(ensure(&root).unwrap().failed, 0);
        assert_eq!(fs::read_to_string(&profile).unwrap(), "kept");
        assert!(fs::read(&linked).is_err(), "a linked file changed");
        assert_eq!(ensure(&root).unwrap(), Report::default());
        set_rights(&linked, "FA");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn opening_the_learning_store_keeps_new_entries_usable() {
        let root = scratch("store");
        let opened = shanjie_core::learn_store::LearnStore::open(&root);
        assert!(opened.is_ok());
        drop(opened);
        assert!(usable(&root), "new entries inherit nothing");
        fs::create_dir(root.join("updates")).unwrap();
        fs::write(root.join("updates/setup.exe"), "").unwrap();
        ensure(&root).unwrap();
        assert!(usable(&root.join("updates")));
        assert!(usable(&root.join("updates/setup.exe")));
        fs::remove_dir_all(root).unwrap();
    }
}
