// Windows filesystem backend. Serialization and validation above this implementation
// are extracted from the pinned upstream module by prepare-core.ps1.
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{GENERIC_READ, GENERIC_WRITE, LocalFree},
    Security::{
        Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SetSecurityInfo, SDDL_REVISION_1, SE_FILE_OBJECT},
        GetSecurityDescriptorSacl, LABEL_SECURITY_INFORMATION,
    },
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_APPEND_DATA, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        GetFileInformationByHandle, SYNCHRONIZE, WRITE_OWNER,
    },
};

fn checked_file(path: &Path, access: u32) -> std::io::Result<(File, BY_HANDLE_FILE_INFORMATION)> {
    let file = OpenOptions::new().access_mode(access)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    if info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok((file, info))
}

fn set_learning_label(file: &File) -> std::io::Result<()> {
    let mut descriptor = null_mut();
    // Change only the mandatory label. Retain the existing owner and DACL.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            windows_sys::core::w!("S:(ML;;NRNW;;;ME)"), SDDL_REVISION_1, &mut descriptor, null_mut(),
        ) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let (mut present, mut defaulted, mut label) = (0, 0, null_mut());
        let result = if GetSecurityDescriptorSacl(descriptor, &mut present, &mut label, &mut defaulted) != 0 {
            let status = SetSecurityInfo(file.as_raw_handle(), SE_FILE_OBJECT, LABEL_SECURITY_INFORMATION,
                null_mut(), null_mut(), null_mut(), label);
            if status == 0 { Ok(()) } else { Err(std::io::Error::from_raw_os_error(status as i32)) }
        } else {
            Err(std::io::Error::last_os_error())
        };
        LocalFree(descriptor);
        result
    }
}

fn protect_existing_file(path: &Path) -> std::io::Result<Option<File>> {
    match checked_file(path, GENERIC_READ | WRITE_OWNER) {
        Ok((file, info)) if info.nNumberOfLinks == 1 => {
            set_learning_label(&file)?;
            Ok(Some(file))
        }
        Ok(_) => Err(ErrorKind::InvalidData.into()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Covers learning files left by earlier Windows builds, including retained copies.
pub fn protect_existing_learning(dir: &Path) -> std::io::Result<()> {
    let metadata = match fs::symlink_metadata(dir) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut result = Ok(());
    for name in [FILE, TMP, CORRUPT] {
        if let Err(error) = protect_existing_file(&dir.join(name)) { result = Err(error); }
    }
    result
}

impl LearnStore {
    pub fn open(dir: &Path) -> Result<(Self, Vec<Record>, Opened), StoreError> {
        io(fs::create_dir_all(dir))?;
        let metadata = io(fs::symlink_metadata(dir))?;
        if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(StoreError::Io);
        }
        let store = Self { dir: dir.to_path_buf() };
        let (records, opened) = store.load()?;
        Ok((store, records, opened))
    }
    fn load(&self) -> Result<(Vec<Record>, Opened), StoreError> {
        let path = self.dir.join(FILE);
        let Some(file) = io(protect_existing_file(&path))? else {
            return Ok((Vec::new(), Opened::Fresh));
        };
        let mut bytes = Vec::new();
        io((&file).take(MAX_BYTES + 1).read_to_end(&mut bytes))?;
        drop(file);
        let mut rows = bytes.split(|&b| b == b'\n');
        if bytes.len() as u64 > MAX_BYTES || rows.next() != Some(HEADER.as_bytes()) {
            io(fs::rename(path, self.dir.join(CORRUPT)))?;
            return Ok((Vec::new(), Opened::Corrupt));
        }
        let mut records = Vec::<Record>::new();
        let mut positions = std::collections::HashMap::new();
        let mut skipped = 0;
        for row in rows.filter(|row| !row.is_empty()) {
            let Some(record) = std::str::from_utf8(row).ok().and_then(parse) else {
                skipped += 1;
                continue;
            };
            let key = (record.context.clone(), record.reading.clone(), record.word.clone());
            if let Some(&index) = positions.get(&key) {
                records[index] = record;
            } else {
                positions.insert(key, records.len());
                records.push(record);
            }
        }
        Ok((records, Opened::Loaded { skipped }))
    }
    pub fn save(&self, records: &[Record]) -> Result<(), StoreError> { self.rewrite(records, false) }
    /// As upstream: a forget renames even when the flush fails, since leaving the forgotten word on
    /// disk is worse than a less durable file.
    pub fn save_forgetting(&self, records: &[Record]) -> Result<(), StoreError> { self.rewrite(records, true) }
    fn rewrite(&self, records: &[Record], rename_unsynced: bool) -> Result<(), StoreError> {
        let mut buffer = String::from(HEADER);
        buffer.push('\n');
        lines(records, &mut buffer);
        let temporary = self.dir.join(TMP);
        remove(&temporary)?;
        let written = (|| {
            let mut file = OpenOptions::new().write(true).create_new(true)
                .access_mode(GENERIC_WRITE | WRITE_OWNER).open(&temporary)?;
            set_learning_label(&file)?;
            file.write_all(buffer.as_bytes())?;
            if file.sync_all().is_err() && !rename_unsynced {
                return Err(std::io::Error::other("sync"));
            }
            drop(file);
            // Rust uses MoveFileExW(REPLACE_EXISTING) on Windows: no delete-then-rename gap.
            fs::rename(&temporary, self.dir.join(FILE))
        })();
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
            return Err(StoreError::Io);
        }
        Ok(())
    }
    pub fn append(&self, records: &[Record]) -> Result<(), StoreError> {
        let mut buffer = String::new();
        lines(records, &mut buffer);
        let (mut file, info) = io(checked_file(&self.dir.join(FILE), FILE_APPEND_DATA | FILE_READ_ATTRIBUTES | SYNCHRONIZE))?;
        let size = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
        if size <= HEADER.len() as u64 || size + buffer.len() as u64 > MAX_BYTES {
            return Err(StoreError::Io);
        }
        io(file.write_all(buffer.as_bytes()))
    }
    pub fn clear(&self) -> Result<(), StoreError> {
        let mut result = Ok(());
        for name in [FILE, TMP, CORRUPT] {
            if let Err(error) = remove(&self.dir.join(name)) { result = Err(error); }
        }
        result
    }
    pub fn dir(&self) -> &Path { &self.dir }
}

#[cfg(test)]
mod windows_store_tests {
    use super::*;

    #[test]
    fn sentence_start_learning_keys_survive_a_windows_store_reopen() {
        let dir = std::env::temp_dir().join(format!("shanjie-sinit-store-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let (store, _, _) = LearnStore::open(&dir).unwrap();
        let keys = ["^>ㄏㄠˇ".to_owned(),
            crate::learn::mid_key(Some("ㄏㄠˇ"), Some("ㄇㄚ˙")).unwrap(),
            crate::learn::fine_key(Some("ㄏㄠˇ"), Some("ㄇㄚ˙"), None).unwrap()];
        let records: Vec<_> = keys.into_iter().map(|context| Record {
            context, reading: vec!["ㄋㄧˇ".into()], word: "妳".into(), weight: 1.0, day: 20_000,
        }).collect();
        store.save(&records).unwrap();
        drop(store);
        let (_, restored, _) = LearnStore::open(&dir).unwrap();
        assert!(restored == records);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn english_prediction_keys_round_trip_with_existing_records() {
        let dir = std::env::temp_dir().join(format!("shanjie-en-store-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let (store, _, _) = LearnStore::open(&dir).unwrap();
        let existing = Record {
            context: "^>ㄏㄠˇ".into(), reading: vec!["ㄋㄧˇ".into()], word: "妳".into(),
            weight: 1.0, day: 20_000,
        };
        let en = Record {
            context: "^en:k".into(), reading: vec!["ㄕㄨ".into()], word: "K書".into(),
            weight: 1.0, day: 20_000,
        };
        store.save(std::slice::from_ref(&existing)).unwrap();
        store.append(std::slice::from_ref(&en)).unwrap();
        OpenOptions::new().append(true).open(dir.join(FILE)).unwrap()
            .write_all("^en:K\tㄕㄨ\tK書\t1\t20000\n".as_bytes()).unwrap();
        let (store, restored, opened) = LearnStore::open(&dir).unwrap();
        assert!(matches!(opened, Opened::Loaded { skipped: 1 }));
        assert!(restored == [existing, en]);
        store.save(&restored).unwrap();
        let (_, rewritten, opened) = LearnStore::open(&dir).unwrap();
        assert!(matches!(opened, Opened::Loaded { skipped: 0 }));
        assert!(restored == rewritten);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
