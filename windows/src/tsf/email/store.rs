use std::{
    fs, io,
    path::Path,
    sync::{mpsc, Arc, Mutex},
};

pub(super) fn part(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+' | '@')
}

fn valid(address: &str) -> bool {
    let Some((name, host)) = address.split_once('@') else {
        return false;
    };
    address.len() <= 254
        && (1..=64).contains(&name.len())
        && name.chars().all(part)
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains("..")
        && host.rsplit_once('.').is_some_and(|(_, suffix)| {
            suffix.len() >= 2 && suffix.bytes().all(|c| c.is_ascii_alphabetic())
        })
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

#[derive(Default)]
struct Book {
    saved: Vec<String>,
    once: Vec<String>,
}

impl Book {
    fn observe(&mut self, address: &str) -> bool {
        if !valid(address) || self.saved.iter().any(|s| s == address) {
            return false;
        }
        if let Some(index) = self.once.iter().position(|s| s == address) {
            self.once.remove(index);
            self.saved.insert(0, address.to_owned());
            self.saved.truncate(128);
            true
        } else {
            self.once.insert(0, address.to_owned());
            self.once.truncate(128);
            false
        }
    }

    fn refresh(&mut self, folder: &Path, address: Option<&str>) -> io::Result<()> {
        let path = folder.join("emails.txt");
        let lock = fs::File::options()
            .create(true)
            .write(true)
            .truncate(false)
            .open(folder.join("emails.lock"))?;
        lock.try_lock().map_err(io::Error::from)?;
        let contents = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        self.saved = contents
            .lines()
            .filter(|s| valid(s))
            .take(128)
            .map(str::to_owned)
            .collect();
        if address.is_some_and(|s| self.observe(s)) {
            let temp = folder.join("emails.tmp");
            fs::write(&temp, self.saved.join("\n"))?;
            fs::rename(temp, path)?;
        }
        Ok(())
    }
}

pub(super) struct Store {
    sender: mpsc::SyncSender<Option<String>>,
    saved: Arc<Mutex<Vec<String>>>,
}

impl Store {
    pub(super) fn start() -> io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Option<String>>(16);
        let saved = Arc::new(Mutex::new(Vec::new()));
        let cache = saved.clone();
        let count = super::super::Count::new();
        std::thread::Builder::new()
            .name("email-store".into())
            .spawn(move || {
                let _count = count;
                let folder = crate::profile::folder();
                let mut book = Book::default();
                while let Ok(address) = receiver.recv() {
                    if let Err(error) = book.refresh(&folder, address.as_deref()) {
                        book.saved.clear();
                        crate::tsf::trace(format_args!("email store: {:?}", error.kind()));
                    }
                    if let Ok(mut list) = cache.lock() {
                        list.clone_from(&book.saved)
                    }
                }
            })?;
        Ok(Self { sender, saved })
    }

    pub(super) fn queue(&self, address: Option<&str>) {
        if address.is_some_and(|s| !valid(s)) {
            return;
        }
        if self.sender.try_send(address.map(str::to_owned)).is_err() {
            crate::tsf::trace(format_args!("email store unavailable"));
        }
    }

    pub(super) fn find(&self, prefix: &str) -> Option<String> {
        if prefix.len() < 3 {
            return None;
        }
        self.saved
            .try_lock()
            .ok()?
            .iter()
            .find(|s| s.starts_with(prefix) && s.len() > prefix.len())
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmed_addresses_survive_reopening_and_deletion() {
        let folder = std::env::temp_dir().join(format!("featherkey-email-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let mut book = Book::default();
        let address = "unit@example.invalid";
        book.refresh(&folder, Some(address)).unwrap();
        let path = folder.join("emails.txt");
        assert!(!path.exists());
        book.refresh(&folder, Some(address)).unwrap();
        let mut reopened = Book::default();
        reopened.refresh(&folder, None).unwrap();
        assert_eq!(reopened.saved, [address]);
        fs::remove_file(path).unwrap();
        reopened.refresh(&folder, None).unwrap();
        assert!(reopened.saved.is_empty());
        fs::remove_file(folder.join("emails.lock")).unwrap();
        fs::remove_dir(folder).unwrap();
    }

    #[test]
    fn learn_only_repeated_complete_addresses() {
        let mut book = Book::default();
        for bad in [
            "a@host",
            "name@@example.org",
            "a@-host.org",
            "a..b@example.org",
            "a@example.org:secret",
        ] {
            assert!(!book.observe(bad));
            assert!(!book.observe(bad));
        }
        assert!(book.once.is_empty());
        let address = "unit+test@example.invalid";
        assert!(!book.observe(address));
        assert!(book.saved.is_empty());
        assert!(book.observe(address));
        assert!(!book.observe(address));
        assert_eq!(book.saved, [address]);
    }
}
