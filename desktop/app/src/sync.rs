//! Keeps places and marks the same as on other devices, through a folder that
//! another app, such as Syncthing, keeps the same everywhere. Every device
//! writes only its own file there and reads the others' (docs/sync.md).
//! Recto itself never goes online.

use std::collections::BTreeMap;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use recto_core::Store;
use serde_json::{Value, json};

use crate::worker::now;

/// A larger file is not from Recto.
const MOST: u64 = 64 << 20;

/// What this device remembers about syncing. It is apart from the settings,
/// so that a backup never takes it to another device.
pub struct Sync {
    path: PathBuf,
    pub folder: Option<PathBuf>,
    device: String,
    /// Other files as they were when they were read last.
    seen: BTreeMap<String, String>,
    /// What this device wrote last, without the time.
    written: Option<u64>,
    /// When it last went well, in milliseconds since 1970, or 0.
    pub at: i64,
}

impl Sync {
    pub fn load(path: PathBuf) -> Self {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let is_id = |id: &&str| id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit());
        Self {
            path,
            folder: value["folder"].as_str().map(PathBuf::from),
            device: value["device"].as_str().filter(is_id).map_or_else(new_id, str::to_owned),
            seen: value["seen"].as_object().into_iter().flatten().filter_map(|(name, seen)| Some((name.clone(), seen.as_str()?.to_owned()))).collect(),
            written: value["written"].as_u64(),
            at: value["at"].as_i64().unwrap_or(0),
        }
    }

    fn save(&self) {
        let value = json!({ "folder": self.folder, "device": self.device, "seen": self.seen, "written": self.written, "at": self.at });
        let beside = self.path.with_extension("new");
        if let Err(error) = std::fs::write(&beside, format!("{value:#}\n")).and_then(|()| std::fs::rename(&beside, &self.path)) {
            eprintln!("recto: what was synced could not be saved: {error}");
        }
    }

    /// Syncs through this folder from now on, or not at all.
    pub fn choose(&mut self, folder: Option<PathBuf>) {
        self.folder = folder;
        self.seen.clear();
        (self.written, self.at) = (None, 0);
        self.save();
    }

    /// Takes in what other devices wrote, and writes what this one knows.
    /// True if anything here changed.
    pub fn run(&mut self, store: &mut Store) -> Result<bool, String> {
        let Some(folder) = self.folder.clone() else { return Ok(false) };
        let own = format!("recto-{}.json", self.device);
        // Never made anew: the folder may be on a drive that is away.
        let entries = std::fs::read_dir(&folder).map_err(|_| "Recto can’t reach the sync folder right now.".to_owned())?;
        let (mut changed, mut has_own) = (false, false);
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            has_own |= name == own;
            if name == own || !name.starts_with("recto-") || !name.ends_with(".json") {
                continue;
            }
            let Ok(about) = entry.metadata() else { continue };
            let modified = about.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok()).map_or(0, |time| time.as_millis());
            let stamp = format!("{modified}:{}", about.len());
            if about.len() > MOST || self.seen.get(&name) == Some(&stamp) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
            match store.merge_sync(&text) {
                Ok(merged) => changed |= merged.books > 0 || merged.annotations > 0,
                // Half written, perhaps; it is read again once it changes.
                Err(recto_core::Error::Malformed(_) | recto_core::Error::Unsupported) => {}
                Err(error) => return Err(format!("The library could not be synced: {error}")),
            }
            self.seen.insert(name, stamp);
        }
        let failed = |error: recto_core::Error| format!("The library could not be synced: {error}");
        // The time of writing is left out when comparing, so that a library
        // that did not change is not written again.
        let same = sum(&store.sync_file(&self.device, &host(), 0).map_err(failed)?);
        if self.written != Some(same) || !has_own {
            let text = store.sync_file(&self.device, &host(), now()).map_err(failed)?;
            write(&folder.join(&own), &text).map_err(|_| "Recto can’t write to the sync folder right now.".to_owned())?;
            self.written = Some(same);
        }
        self.at = now();
        self.save();
        Ok(changed)
    }
}

/// Written beside and moved over, so that no other device sees half a file.
pub fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let beside = path.with_file_name(format!(".{name}.new"));
    std::fs::write(&beside, text).and_then(|()| std::fs::rename(&beside, path)).inspect_err(|_| _ = std::fs::remove_file(&beside))
}

/// Tells one file from another; only ever compared on this device.
fn sum(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |sum, byte| (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

/// 32 random hexadecimal digits. The keys of the standard library's hash maps
/// come from the system's random numbers.
fn new_id() -> String {
    let part = |salt: u8| RandomState::new().hash_one(salt);
    format!("{:016x}{:016x}", part(0), part(1))
}

/// What people call this computer.
fn host() -> String {
    let linux = || std::fs::read_to_string("/proc/sys/kernel/hostname").ok();
    let name = std::env::var("COMPUTERNAME").ok().or_else(linux).unwrap_or_default();
    if name.trim().is_empty() { "Computer".into() } else { name.trim().to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_core::{Annotation, Identity, Position};

    #[test]
    fn two_devices_agree_through_a_folder() {
        let home = std::env::temp_dir().join(format!("recto-sync-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&home);
        let folder = home.join("shared");
        std::fs::create_dir_all(&folder).unwrap();
        let book = Identity { fingerprint: "f1".into(), title: "A book".into(), ..Default::default() };
        let device = |name: &str| {
            let mut store = Store::open(&home.join(format!("{name}.db")).to_string_lossy()).unwrap();
            let id = store.record_open(&book, name, 10).unwrap().0;
            let mut sync = Sync::load(home.join(format!("{name}.json")));
            sync.choose(Some(folder.clone()));
            (store, sync, id)
        };
        let (mut desk, mut desk_sync, on_desk) = device("desk");
        let (mut phone, mut phone_sync, on_phone) = device("phone");

        let place = |offset| Position { chapter: 1, offset, quote: "q".into(), normalizer: 1 };
        phone.save_position(on_phone, &place(500), 0.4, 2_000).unwrap();
        phone.save_annotation(&Annotation { book: on_phone, start: 3, end: 9, quote: "words".into(), created_at: 5, ..Default::default() }).unwrap();
        assert_eq!(phone_sync.run(&mut phone), Ok(false));
        assert_eq!(desk_sync.run(&mut desk), Ok(true));
        assert_eq!(desk.known("f1").unwrap().unwrap().1.offset, 500);
        assert_eq!(desk.annotations(on_desk).unwrap().len(), 1);
        // Nothing new: nothing is read or written again, even after a restart.
        let own = folder.join(format!("recto-{}.json", desk_sync.device));
        let before = std::fs::read_to_string(&own).unwrap();
        let mut desk_sync = Sync::load(home.join("desk.json"));
        assert_eq!(desk_sync.run(&mut desk), Ok(false));
        assert_eq!(std::fs::read_to_string(&own).unwrap(), before);

        // Back the other way, past something that is not from Recto.
        std::fs::write(folder.join("recto-broken.json"), "{\"rectoSync\": 1, \"boo").unwrap();
        desk.save_position(on_desk, &place(900), 0.7, 3_000).unwrap();
        assert_eq!(desk_sync.run(&mut desk), Ok(false));
        assert_eq!(phone_sync.run(&mut phone), Ok(true));
        assert_eq!(phone.known("f1").unwrap().unwrap().1.offset, 900);

        // A folder that is away is said, and not made anew.
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(desk_sync.run(&mut desk).is_err());
        assert!(!folder.exists());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn ids_are_long_and_never_the_same() {
        let (one, two) = (new_id(), new_id());
        assert_eq!(one.len(), 32);
        assert_ne!(one, two);
    }
}
