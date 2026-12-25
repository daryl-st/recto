//! The fonts books are set in: those that come with Recto, and files the
//! reader added, which are copied into its folder.

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use recto_core::font_info;

use crate::settings::FAMILIES;

/// Fonts for Chinese, Japanese and Korean are large.
const LARGEST: u64 = 40 << 20;

/// A family the reader added. The files stay in memory for as long as Recto
/// runs, as pages may still show them.
struct Own {
    name: &'static str,
    faces: Vec<&'static [u8]>,
    is_gone: bool,
}

/// They keep their number while Recto runs. In the settings they go by name.
static OWN: RwLock<Vec<Own>> = RwLock::new(Vec::new());

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Font {
    pub index: usize,
    /// What it is called, and the family in its files.
    pub label: &'static str,
    pub family: &'static str,
    pub feel: &'static str,
    pub is_own: bool,
}

fn learn(data: Vec<u8>) -> recto_core::Result<(&'static str, &'static [u8])> {
    let info = font_info(&data)?;
    let data: &'static [u8] = data.leak();
    let mut own = OWN.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    let family = match own.iter_mut().position(|own| own.name == info.family) {
        Some(at) => &mut own[at],
        None => {
            own.push(Own { name: info.family.leak(), faces: Vec::new(), is_gone: false });
            own.last_mut().expect("just added")
        }
    };
    family.is_gone = false;
    family.faces.push(data);
    Ok((family.name, data))
}

/// Reads those that were added before.
pub fn load(folder: &Path) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|kind| kind == "ttf")).collect();
    files.sort();
    for data in files.iter().filter_map(|file| std::fs::read(file).ok()) {
        _ = learn(data);
    }
}

/// The name of a file for a font: letters and digits of its family, and what
/// tells it from the others of that family.
fn file_name(family: &str, weight: u16, italic: bool) -> String {
    let family: String = family.chars().map(|letter| if letter.is_alphanumeric() { letter } else { '-' }).collect();
    format!("{family}-{weight}{}.ttf", if italic { "i" } else { "" })
}

/// Copies font files into the folder. Returns the last good family, the files
/// that are new, and what went wrong.
pub fn add(folder: &Path, files: &[PathBuf]) -> (Option<&'static str>, Vec<&'static [u8]>, Option<String>) {
    let (mut last, mut new, mut problem) = (None, Vec::new(), None);
    for file in files {
        let read = || -> recto_core::Result<Vec<u8>> {
            if std::fs::metadata(file)?.len() > LARGEST {
                return Err(recto_core::Error::Unsupported);
            }
            Ok(std::fs::read(file)?)
        };
        let kept = read().and_then(|data| {
            let info = font_info(&data)?;
            std::fs::create_dir_all(folder)?;
            std::fs::write(folder.join(file_name(&info.family, info.weight, info.italic)), &data)?;
            learn(data)
        });
        match kept {
            Ok((family, data)) => {
                last = Some(family);
                new.push(data);
            }
            Err(recto_core::Error::Unsupported) => problem = Some("Choose TTF or OTF font files."),
            Err(_) => problem = Some("That font can’t be used."),
        }
    }
    let problem = problem.map(|problem| if last.is_some() { "Some files were left out, as they aren’t fonts that can be used." } else { problem });
    (last, new, problem.map(str::to_owned))
}

/// Deletes the copies of a family. Pages that show it keep it until they are
/// laid out again.
pub fn remove(folder: &Path, family: &str) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let is_it = std::fs::read(entry.path()).ok().and_then(|data| font_info(&data).ok()).is_some_and(|info| info.family == family);
        if is_it {
            _ = std::fs::remove_file(entry.path());
        }
    }
    let mut own = OWN.write().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(own) = own.iter_mut().find(|own| own.name == family) {
        own.is_gone = true;
    }
}

fn read<T>(read: impl FnOnce(&[Own]) -> T) -> T {
    read(&OWN.read().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

/// All there are to choose from.
pub fn all() -> Vec<Font> {
    let mut all: Vec<Font> = FAMILIES.iter().enumerate().map(|(index, &(label, family, feel))| Font { index, label, family, feel, is_own: false }).collect();
    read(|own| {
        let mine = own.iter().enumerate().filter(|(_, own)| !own.is_gone);
        all.extend(mine.map(|(at, own)| Font { index: FAMILIES.len() + at, label: own.name, family: own.name, feel: "Added by you", is_own: true }));
    });
    all
}

/// The family with this number, or the first if there is none.
pub fn family(index: usize) -> &'static str {
    match FAMILIES.get(index) {
        Some((_, family, _)) => family,
        None => read(|own| own.get(index - FAMILIES.len()).filter(|own| !own.is_gone).map(|own| own.name)).unwrap_or(FAMILIES[0].1),
    }
}

/// The number of one that was added.
pub fn own(name: &str) -> Option<usize> {
    read(|own| own.iter().position(|own| own.name == name && !own.is_gone)).map(|at| FAMILIES.len() + at)
}

/// Every file that was added.
pub fn files() -> Vec<&'static [u8]> {
    read(|own| own.iter().flat_map(|own| own.faces.iter().copied()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_is_kept_and_known_by_its_name() {
        let folder = std::env::temp_dir().join(format!("recto-fonts-{}", std::process::id()));
        let (from, kept) = (folder.join("from"), folder.join("kept"));
        std::fs::create_dir_all(&from).unwrap();
        let font = from.join("some font.otf");
        std::fs::write(&font, include_bytes!("../fonts/vollkorn-italic.ttf")).unwrap();
        std::fs::write(from.join("no font.ttf"), "text").unwrap();
        assert_eq!(add(&kept, &[from.join("no font.ttf")]), (None, Vec::new(), Some("Choose TTF or OTF font files.".into())));
        let (name, new, problem) = add(&kept, &[font, from.join("no font.ttf")]);
        assert_eq!((name, new.len(), problem.is_some()), (Some("Vollkorn"), 1, true));
        let index = own("Vollkorn").unwrap();
        assert!(index >= FAMILIES.len() && family(index) == "Vollkorn");
        assert!(all().iter().any(|font| font.index == index && font.is_own));
        remove(&kept, "Vollkorn");
        assert_eq!((own("Vollkorn"), family(index), std::fs::read_dir(&kept).unwrap().count()), (None, FAMILIES[0].1, 0));
        assert_eq!(family(999), FAMILIES[0].1);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
