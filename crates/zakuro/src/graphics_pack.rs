//! The Graphics Pack: the redrawn menu and HUD art UprisingHack downloads, for
//! a 1080p or a 4K window, with the lettering of the languages the player has.
//!
//! It isn't part of UprisingHack or its releases. A host keeps the files and a
//! list of them, `graphics.toml`, signed by the maintainer's key: the host is
//! only trusted to have them, not to say what they are. With no host or key
//! built in there is nothing to offer, and no menu speaks of it.
//!
//! It lies in `<data_dir>/graphics_pack/`, a folder for each part, under the
//! player's Mods (`zakuro_core::mods::texture_packs`). A download is made ready
//! beside it and takes its place when a game starts, so a running one never
//! loses a picture it has yet to read.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::archive::{self, ExtractLimits};
use crate::compiler::{fetch, Fetcher};
use crate::settings::Language;

/// where the packs are, without the slash at the end. None yet.
const HOST: &str = "";
/// the maintainer's public key, in hex. None yet.
const KEY: &str = "";

const LIST: &str = "graphics.toml";
/// the layout of the list this build reads
const FORMAT: u32 = 1;
/// the part every language needs
const BASE: &str = "base";
/// what is installed, in the pack's folder
const INSTALLED: &str = "installed.toml";

/// the graphics the player picked
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Graphics {
    /// the game's own pictures
    #[default]
    #[serde(rename = "original")]
    Original,
    #[serde(rename = "1080p")]
    Hd,
    #[serde(rename = "4k")]
    Uhd,
}

impl Graphics {
    pub const ALL: [Graphics; 3] = [Graphics::Original, Graphics::Hd, Graphics::Uhd];

    pub fn name(self) -> &'static str {
        match self {
            Graphics::Original => "Original",
            Graphics::Hd => "1080p",
            Graphics::Uhd => "4K",
        }
    }

    /// the resolution it is made for, in the console's 240 lines
    pub fn resolution(self) -> Option<u32> {
        match self {
            Graphics::Original => None,
            Graphics::Hd => Some(5),
            Graphics::Uhd => Some(9),
        }
    }

    /// the one that fits a display with that many lines
    pub fn for_display(lines: u32) -> Graphics {
        if lines > 1440 { Graphics::Uhd } else { Graphics::Hd }
    }
}

/// one file of the list
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Listed {
    size: Graphics,
    /// `base`, or the language it letters, as `ja`
    part: String,
    name: String,
    bytes: u64,
    sha256: String,
}

/// the signed list of a pack's files
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Catalogue {
    format: u32,
    /// goes up with every pack, so an older list can't take a newer pack away
    version: u32,
    #[serde(rename = "file")]
    files: Vec<Listed>,
}

impl Catalogue {
    fn read(text: &[u8], signature: &[u8], key: &VerifyingKey) -> Result<Catalogue, String> {
        let signature = Signature::from_slice(signature).map_err(|_| "The list of graphics isn't signed.".to_owned())?;
        key.verify_strict(text, &signature).map_err(|_| "The list of graphics isn't signed by UprisingHack's maintainer.".to_owned())?;
        let list: Catalogue = std::str::from_utf8(text)
            .map_err(|error| error.to_string())
            .and_then(|text| toml::from_str(text).map_err(|error| error.to_string()))
            .map_err(|error| format!("The list of graphics can't be read: {error}"))?;
        if list.format != FORMAT {
            return Err("These graphics need a newer UprisingHack.".to_owned());
        }
        // both become file names here
        let plain = |name: &str| !name.is_empty() && !name.starts_with('.') && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
        if list.files.iter().any(|file| !plain(&file.name) || !plain(&file.part) || file.bytes == 0) {
            return Err("The list of graphics names a file it can't have.".to_owned());
        }
        Ok(list)
    }

    /// the files of a size with the lettering of those languages
    fn files(&self, size: Graphics, languages: &[Language]) -> Vec<&Listed> {
        self.files.iter().filter(|file| file.size == size && (file.part == BASE || languages.iter().any(|&language| letters(language) == Some(&file.part)))).collect()
    }

    /// how much a size is to download, none when the list lacks it
    pub fn bytes(&self, size: Graphics, languages: &[Language]) -> Option<u64> {
        let files = self.files(size, languages);
        files.iter().any(|file| file.part == BASE).then(|| files.iter().map(|file| file.bytes).sum())
    }

    /// has this something the installed pack lacks: redrawn pictures, or a language's lettering
    pub fn adds_to(&self, installed: &Installed, languages: &[Language]) -> bool {
        self.version >= installed.version
            && self.files(installed.size, languages).iter().any(|file| !installed.parts.iter().any(|part| part.part == file.part && part.sha256 == file.sha256))
    }
}

/// what the parts go by for the languages that could have their own lettering
fn letters(language: Language) -> Option<&'static str> {
    match language {
        Language::Japanese => Some("ja"),
        Language::German => Some("de"),
        Language::Italian => Some("it"),
        Language::French => Some("fr"),
        Language::Spanish => Some("es"),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Part {
    part: String,
    sha256: String,
}

/// the pack in the data folder
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    version: u32,
    pub size: Graphics,
    #[serde(default)]
    parts: Vec<Part>,
}

fn place(data_dir: &Path) -> PathBuf {
    data_dir.join(zakuro_core::mods::GRAPHICS_PACK)
}

/// one waiting for the next game to start
fn ready(data_dir: &Path) -> PathBuf {
    data_dir.join("graphics_pack.ready")
}

fn at(dir: &Path) -> Option<Installed> {
    toml::from_str(&fs::read_to_string(dir.join(INSTALLED)).ok()?).ok()
}

/// the pack the next game starts with, none for the game's own pictures
pub fn installed(data_dir: &Path) -> Option<Installed> {
    at(&ready(data_dir)).or_else(|| at(&place(data_dir))).filter(|pack| pack.size != Graphics::Original)
}

/// puts the pack made ready in its place, before a game reads it; says if there was one
pub fn activate(data_dir: &Path) -> bool {
    let (place, ready) = (place(data_dir), ready(data_dir));
    if at(&ready).is_none() {
        return false;
    }
    let old = data_dir.join("graphics_pack.old");
    let moved = clear(&old)
        .and_then(|()| if place.exists() { fs::rename(&place, &old).map_err(|error| told(&place, error)) } else { Ok(()) })
        .and_then(|()| fs::rename(&ready, &place).map_err(|error| told(&ready, error)));
    match moved {
        Ok(()) => {
            let _ = clear(&old);
            true
        }
        Err(error) => {
            log::warn!("the new graphics stay aside, {error}");
            if !place.exists() {
                let _ = fs::rename(&old, &place);
            }
            false
        }
    }
}

/// back to the game's own pictures, from the next start
pub fn remove(data_dir: &Path) -> Result<(), String> {
    clear(&ready(data_dir))?;
    if !place(data_dir).exists() {
        return Ok(());
    }
    // an empty pack takes its place, like any other
    let partial = partial(data_dir);
    clear(&partial)?;
    finish(data_dir, &partial, &Installed { version: 0, size: Graphics::Original, parts: Vec::new() })
}

fn partial(data_dir: &Path) -> PathBuf {
    data_dir.join("graphics_pack.partial")
}

fn finish(data_dir: &Path, partial: &Path, pack: &Installed) -> Result<(), String> {
    fs::create_dir_all(partial).map_err(|error| told(partial, error))?;
    let text = toml::to_string(pack).map_err(|error| error.to_string())?;
    fs::write(partial.join(INSTALLED), text).map_err(|error| told(partial, error))?;
    let ready = ready(data_dir);
    clear(&ready)?;
    fs::rename(partial, &ready).map_err(|error| told(&ready, error))
}

fn told(path: &Path, error: std::io::Error) -> String {
    format!("{}: {error}", path.display())
}

fn clear(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(told(dir, error)),
        _ => Ok(()),
    }
}

/// the host and the key its list is signed with
#[derive(Debug, Clone)]
pub struct Source {
    host: String,
    key: VerifyingKey,
}

impl Source {
    /// the one built in, or the one KIU_GRAPHICS_HOST and KIU_GRAPHICS_KEY name to try a pack out
    pub fn find() -> Option<Source> {
        let named = |name: &str, built_in: &str| std::env::var(name).unwrap_or_else(|_| built_in.to_owned());
        Source::new(&named("KIU_GRAPHICS_HOST", HOST), &named("KIU_GRAPHICS_KEY", KEY))
    }

    fn new(host: &str, key: &str) -> Option<Source> {
        let bytes: Vec<u8> = (0..key.len()).step_by(2).map(|at| u8::from_str_radix(key.get(at..at + 2)?, 16).ok()).collect::<Option<_>>()?;
        let key = VerifyingKey::from_bytes(&bytes.try_into().ok()?).ok()?;
        (!host.is_empty()).then(|| Source { host: host.trim_end_matches('/').to_owned(), key })
    }

    fn url(&self, name: &str) -> String {
        format!("{}/{name}", self.host)
    }

    /// the list the host has now, once its signature holds
    pub fn catalogue(&self) -> Result<Catalogue, String> {
        let fetcher = fetcher()?;
        let get = |name: &str| {
            fetcher.bytes(&self.url(name)).ok_or_else(|| "The graphics can't be reached. Check the connection.".to_owned())
        };
        Catalogue::read(&get(LIST)?, &get(&format!("{LIST}.sig"))?, &self.key)
    }
}

fn fetcher() -> Result<Fetcher, String> {
    Fetcher::find().ok_or_else(|| "UprisingHack downloads with curl or wget, and this computer has neither.".to_owned())
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    Downloading(f32),
    Installing,
    Done,
    Failed(String),
}

/// a download, on a thread of its own
pub struct Job {
    pub size: Graphics,
    stage: Arc<Mutex<Stage>>,
    cancel: Arc<AtomicBool>,
}

impl Job {
    pub fn start(source: Source, data_dir: PathBuf, size: Graphics, languages: Vec<Language>) -> Job {
        let job = Job { size, stage: Arc::new(Mutex::new(Stage::Downloading(0.0))), cancel: Arc::default() };
        let (stage, cancel) = (job.stage.clone(), job.cancel.clone());
        std::thread::spawn(move || {
            let tell = |now: Stage| *stage.lock().unwrap() = now;
            let end = match install(&source, &data_dir, size, &languages, &tell, &cancel) {
                Ok(()) => Stage::Done,
                Err(error) => {
                    log::warn!("the {} graphics: {error}", size.name());
                    let _ = clear(&partial(&data_dir));
                    Stage::Failed(error)
                }
            };
            tell(end);
        });
        job
    }

    pub fn stage(&self) -> Stage {
        self.stage.lock().unwrap().clone()
    }

    pub fn going(&self) -> bool {
        matches!(self.stage(), Stage::Downloading(_) | Stage::Installing)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// makes a size of the pack ready for the next game: what's installed already is kept, the rest downloaded
fn install(source: &Source, data_dir: &Path, size: Graphics, languages: &[Language], tell: &dyn Fn(Stage), cancel: &AtomicBool) -> Result<(), String> {
    let list = source.catalogue()?;
    if list.bytes(size, languages).is_none() {
        return Err(format!("There are no {} graphics yet.", size.name()));
    }
    let had = [ready(data_dir), place(data_dir)].into_iter().find_map(|dir| Some((at(&dir)?, dir)));
    if let Some((pack, _)) = &had {
        if pack.version > list.version {
            return Err("The host has older graphics than these.".to_owned());
        }
    }
    let files = list.files(size, languages);
    let partial = partial(data_dir);
    let kept = |file: &Listed| {
        let (pack, dir) = had.as_ref()?;
        let same = pack.size == size && pack.parts.iter().any(|part| part.part == file.part && part.sha256 == file.sha256);
        Some(dir.join(&file.part)).filter(|dir| same && dir.is_dir())
    };
    if let Some((pack, _)) = had.as_ref().filter(|(pack, _)| pack.parts.len() == files.len()) {
        if files.iter().all(|file| kept(file).is_some()) && pack.version == list.version {
            return Ok(());
        }
    }
    clear(&partial)?;
    fs::create_dir_all(&partial).map_err(|error| told(&partial, error))?;
    let total: u64 = files.iter().filter(|file| kept(file).is_none()).map(|file| file.bytes).sum();
    let mut before = 0;
    for file in &files {
        let to = partial.join(&file.part);
        if let Some(from) = kept(file) {
            archive::extract_to(&from, &to, &LIMITS).map_err(|error| error.to_string())?;
            continue;
        }
        let zip = partial.join(format!("{}.part", file.name));
        let arrived = |part: f32| tell(Stage::Downloading((before as f32 + part * file.bytes as f32) / total as f32));
        fetch(fetcher()?, &source.url(&file.name), &zip, file.bytes, &arrived, cancel).map_err(|error| {
            if error == "cancelled" {
                return error;
            }
            log::warn!("{}: {error}", source.url(&file.name));
            "The download stopped. Check the connection.".to_owned()
        })?;
        before += file.bytes;
        verify(&zip, file)?;
        if before == total {
            tell(Stage::Installing);
        }
        archive::extract_to(&zip, &to, &LIMITS).map_err(|error| error.to_string())?;
        only_pictures(&to)?;
        fs::remove_file(&zip).map_err(|error| told(&zip, error))?;
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".to_owned());
    }
    let parts = files.iter().map(|file| Part { part: file.part.clone(), sha256: file.sha256.clone() }).collect();
    finish(data_dir, &partial, &Installed { version: list.version, size, parts })
}

/// a 4K pack is a few thousand pictures of up to 30 MB at the most
const LIMITS: ExtractLimits = ExtractLimits { max_entries: 8192, max_entry_bytes: 64 << 20, max_total_bytes: 2 << 30, max_depth: 4 };

fn verify(path: &Path, file: &Listed) -> Result<(), String> {
    let mut read = fs::File::open(path).map_err(|error| told(path, error))?;
    let (mut hash, mut bytes, mut buffer) = (Sha256::new(), 0, vec![0; 1 << 16]);
    loop {
        match read.read(&mut buffer).map_err(|error| told(path, error))? {
            0 => break,
            count => {
                hash.update(&buffer[..count]);
                bytes += count as u64;
            }
        }
    }
    let sum: String = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    match bytes == file.bytes && sum.eq_ignore_ascii_case(&file.sha256) {
        true => Ok(()),
        false => Err(format!("{} arrived damaged.", file.name)),
    }
}

/// a part replaces pictures and nothing else of the game
fn only_pictures(part: &Path) -> Result<(), String> {
    let entries = archive::inspect(part, &LIMITS).map_err(|error| error.to_string())?;
    let fits = |path: &Path| {
        let folder = path.components().next().and_then(|first| first.as_os_str().to_str());
        matches!(folder, Some("textures" | "dynamic_input_textures"))
    };
    let picture = |path: &Path| matches!(path.extension().and_then(|end| end.to_str()), Some("png" | "json"));
    match entries.iter().find(|entry| !fits(&entry.rel_path) || (!entry.is_dir && !picture(&entry.rel_path))) {
        Some(entry) => Err(format!("The graphics have a file that isn't a picture, {}.", entry.rel_path.display())),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::test_helpers::{write_zip, ZipSpec};
    use ed25519_dalek::{Signer, SigningKey};

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("graphics_pack-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn signer() -> SigningKey {
        SigningKey::from_bytes(&[7; 32])
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// puts a pack on a host in a folder: (size, part, the files in it)
    fn publish(host: &Path, version: u32, parts: &[(&str, &str, &[(&str, &[u8])])]) {
        let mut list = format!("format = 1\nversion = {version}\n");
        for (size, part, files) in parts {
            let name = format!("graphics-{version}-{size}-{part}.zip");
            let specs: Vec<_> = files.iter().map(|&(name, data)| ZipSpec::stored(name, data)).collect();
            write_zip(&host.join(&name), &specs);
            let zip = fs::read(host.join(&name)).unwrap();
            list += &format!("[[file]]\nsize = \"{size}\"\npart = \"{part}\"\nname = \"{name}\"\nbytes = {}\nsha256 = \"{}\"\n", zip.len(), hex(&Sha256::digest(&zip)));
        }
        fs::write(host.join("graphics.toml.sig"), signer().sign(list.as_bytes()).to_bytes()).unwrap();
        fs::write(host.join("graphics.toml"), list).unwrap();
    }

    fn source(host: &Path) -> Source {
        Source::new(&format!("file://{}", host.display()), &hex(signer().verifying_key().as_bytes())).unwrap()
    }

    fn get(host: &Path, data: &Path, size: Graphics, languages: &[Language]) -> Result<(), String> {
        install(&source(host), data, size, languages, &|_| {}, &AtomicBool::new(false))
    }

    /// curl reads files as it does a host's; wget doesn't
    fn curl() -> bool {
        cfg!(unix) && Fetcher::find() == Some(Fetcher::Curl)
    }

    const PICTURE: &str = "textures/tex1_8x8_0123456789ABCDEF_9_mip0.png";

    #[test]
    fn nothing_is_offered_without_a_host_and_a_key() {
        let key = hex(signer().verifying_key().as_bytes());
        assert!(Source::new("", &key).is_none());
        assert!(Source::new("https://example.test", "").is_none());
        assert!(Source::new("https://example.test", "not a key").is_none());
        assert_eq!(Source::new("https://example.test/hd/", &key).unwrap().url("a"), "https://example.test/hd/a");
    }

    #[test]
    fn only_a_list_the_maintainer_signed_is_read() {
        let key = signer().verifying_key();
        let list = b"format = 1\nversion = 2\nfile = []\n";
        let sign = |text: &[u8]| signer().sign(text).to_bytes();
        assert_eq!(Catalogue::read(list, &sign(list), &key).unwrap().version, 2);
        assert!(Catalogue::read(b"format = 1\nversion = 3\nfile = []\n", &sign(list), &key).unwrap_err().contains("maintainer"));
        let other = SigningKey::from_bytes(&[8; 32]).sign(list).to_bytes();
        assert!(Catalogue::read(list, &other, &key).unwrap_err().contains("maintainer"));
        assert!(Catalogue::read(list, b"", &key).is_err());
        let newer = b"format = 2\nversion = 2\nfile = []\n";
        assert!(Catalogue::read(newer, &sign(newer), &key).unwrap_err().contains("newer UprisingHack"));
        for name in ["../a.zip", "a/b.zip", ".hidden", ""] {
            let list = format!("format = 1\nversion = 2\n[[file]]\nsize = \"4k\"\npart = \"base\"\nname = \"{name}\"\nbytes = 3\nsha256 = \"\"\n");
            assert!(Catalogue::read(list.as_bytes(), &sign(list.as_bytes()), &key).is_err(), "{name}");
        }
    }

    #[test]
    fn a_pack_has_the_lettering_of_the_languages_picked() {
        if !curl() { return }
        let (host, data) = (folder("languages-host"), folder("languages-data"));
        publish(&host, 1, &[("1080p", "base", &[(PICTURE, b"hd")]), ("1080p", "ja", &[(PICTURE, b"hd ja")]), ("4k", "base", &[(PICTURE, b"uhd")])]);
        get(&host, &data, Graphics::Hd, &[Language::English]).unwrap();
        let list = source(&host).catalogue().unwrap();
        let pack = installed(&data).unwrap();
        assert!(!list.adds_to(&pack, &[Language::English, Language::German]), "no German lettering is drawn");
        assert!(list.adds_to(&pack, &[Language::Japanese]));
        assert!(list.bytes(Graphics::Hd, &[Language::Japanese]) > list.bytes(Graphics::Hd, &[]));
        assert_eq!(list.bytes(Graphics::Original, &[]), None);

        // it waits for a game to start
        assert!(zakuro_core::mods::texture_packs(&data, 1).is_empty());
        activate(&data);
        assert_eq!(zakuro_core::mods::texture_packs(&data, 1), [place(&data).join("base/textures")]);
        // the base is there already, so only the lettering comes
        fs::remove_file(host.join("graphics-1-1080p-base.zip")).unwrap();
        get(&host, &data, Graphics::Hd, &[Language::Japanese]).unwrap();
        activate(&data);
        assert_eq!(zakuro_core::mods::texture_packs(&data, 1), [place(&data).join("base/textures"), place(&data).join("ja/textures")]);
        assert_eq!(fs::read(place(&data).join("base").join(PICTURE)).unwrap(), b"hd");
        assert!(!list.adds_to(&installed(&data).unwrap(), &[Language::Japanese]));

        // another size takes its place whole, and Original leaves nothing
        get(&host, &data, Graphics::Uhd, &[Language::Japanese]).unwrap();
        activate(&data);
        assert_eq!(installed(&data).unwrap().size, Graphics::Uhd);
        assert_eq!(fs::read(place(&data).join("base").join(PICTURE)).unwrap(), b"uhd");
        assert!(!place(&data).join("ja").exists());
        remove(&data).unwrap();
        assert_eq!(installed(&data), None);
        assert!(place(&data).join("base").exists(), "a running game still reads it");
        activate(&data);
        assert!(zakuro_core::mods::texture_packs(&data, 1).is_empty());
        let left: Vec<_> = fs::read_dir(&data).unwrap().flatten().map(|entry| entry.file_name()).collect();
        assert_eq!(left, ["graphics_pack"]);
        fs::remove_dir_all(host).unwrap();
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn what_isnt_as_listed_leaves_the_pack_there_was() {
        if !curl() { return }
        let (host, data) = (folder("damaged-host"), folder("damaged-data"));
        publish(&host, 2, &[("1080p", "base", &[(PICTURE, b"first")])]);
        get(&host, &data, Graphics::Hd, &[]).unwrap();
        activate(&data);
        let before = installed(&data);

        publish(&host, 3, &[("1080p", "base", &[(PICTURE, b"second")])]);
        let zip = host.join("graphics-3-1080p-base.zip");
        let mut bytes = fs::read(&zip).unwrap();
        bytes[40] ^= 1;
        fs::write(&zip, bytes).unwrap();
        assert!(get(&host, &data, Graphics::Hd, &[]).unwrap_err().contains("damaged"));
        publish(&host, 4, &[("1080p", "base", &[("romfs/us/0.arc", b"not a picture")])]);
        assert!(get(&host, &data, Graphics::Hd, &[]).unwrap_err().contains("isn't a picture"));
        publish(&host, 1, &[("1080p", "base", &[(PICTURE, b"older")])]);
        assert!(get(&host, &data, Graphics::Hd, &[]).unwrap_err().contains("older"));
        assert!(!source(&host).catalogue().unwrap().adds_to(before.as_ref().unwrap(), &[]));
        assert!(get(&host, &data, Graphics::Uhd, &[]).is_err());

        assert_eq!(installed(&data), before);
        assert_eq!(fs::read(place(&data).join("base").join(PICTURE)).unwrap(), b"first");
        fs::remove_dir_all(host).unwrap();
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn the_size_fits_the_display() {
        for (lines, size) in [(720, Graphics::Hd), (1080, Graphics::Hd), (1440, Graphics::Hd), (2160, Graphics::Uhd)] {
            assert_eq!(Graphics::for_display(lines), size, "{lines}");
        }
        assert!(Graphics::ALL.iter().filter_map(|size| size.resolution()).all(|scale| scale <= zakuro_gpu::MAX_SCALE));
    }
}
