//! The managed C compiler and its installation in UprisingHack's tools folder.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use recomp3ds::compile::{Compiler, Optimization};

/// the release Zakuro downloads
const VERSION: &str = "0.17.0";
const LLVM_MINGW_VERSION: &str = "20261117";

pub fn download_name() -> &'static str {
    if cfg!(windows) { "LLVM-MinGW Clang" } else { "Zig" }
}

/// the computer's own compiler (or CC's), at -O1 like the downloaded one, so every build is the same
#[cfg(not(windows))]
fn system() -> Result<Compiler, String> {
    recomp3ds::compile::check(None).map(|compiler| compiler.optimizing(Optimization::O1))
}

#[cfg(windows)]
fn system() -> Result<Compiler, String> {
    let configured = std::env::var("CC").is_ok_and(|cc| !cc.trim().is_empty());
    let candidates = configured.then(Compiler::find).flatten().into_iter().chain([
        Compiler::new("gcc", &[]),
        Compiler::new("clang", &[]),
        Compiler::new("cc", &[]),
        Compiler::new("zig", &["cc"]),
    ])
    .chain(std::env::var_os("ProgramFiles").filter(|dir| !dir.is_empty()).map(|dir| {
        Compiler::new(PathBuf::from(dir).join("LLVM/bin/clang.exe"), &[])
    }));
    candidates.filter_map(probe).next().ok_or_else(|| "No installed C compiler could build a Windows DLL".to_owned())
}

#[cfg(windows)]
fn probe(compiler: Compiler) -> Option<Compiler> {
    use recomp3ds::compile::{Pace, compile};

    if !compiler.runs() {
        return None;
    }
    let compiler = compiler.optimizing(Optimization::O1);
    // A version check alone accepts compilers with missing linkers or SDKs.
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let dir = std::env::temp_dir().join(format!("uprising-compiler-{}-{nonce}", std::process::id()));
    if let Err(error) = std::fs::create_dir(&dir) {
        log::warn!("Could not create compiler probe directory: {error}");
        return None;
    }
    let source = "probe.c";
    let arch = if cfg!(target_arch = "aarch64") { "__aarch64__" } else { "__x86_64__" };
    let result = std::fs::write(
        dir.join(source),
        format!("#if !defined(_WIN32) || !defined({arch})\n#error Wrong compiler target\n#endif\n#include <stdint.h>\n__declspec(dllexport) uint32_t probe(void) {{ return 0; }}\n"),
    )
    .map_err(|error| error.to_string())
    .and_then(|()| compile(&compiler, &dir, &[source.to_owned()], &dir.join("probe.dll"), &|_, _| true, Pace::Full));
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(error) = result {
        log::debug!("Compiler probe failed for {}: {error}", compiler.describe());
        return None;
    }
    Some(compiler)
}

/// the compiler to recompile w/, no questions asked: on Windows the LLVM-MinGW UprisingHack downloaded, else the
/// computer's own, else (elsewhere) the downloaded Zig. An earlier Zig download isn't one of them, see earlier_zig
pub fn available(tools: Option<&Path>) -> Result<Compiler, String> {
    let managed = || tools.and_then(installed);
    if cfg!(windows) {
        if let Some(compiler) = managed() {
            return Ok(compiler);
        }
    }
    system().or_else(|error| managed().ok_or(error))
}

/// what the compiler check found
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    /// a compiler to recompile w/ right away
    Use(Compiler),
    /// the download is worth offering, into tools; instead is the compiler there is meanwhile, slower than the
    /// download, if any, w/ the name the player knows it by
    Offer { tools: PathBuf, instead: Option<(Compiler, String)> },
}

/// looks for a compiler, and says when downloading one is worth asking about: when there's none, or on Windows
/// when there's only GCC or Zig, which LLVM-MinGW's Clang recompiles faster than
pub fn find(tools: Option<&Path>) -> Result<Found, String> {
    let managed = tools.and_then(installed);
    if let (true, Some(compiler)) = (cfg!(windows), &managed) {
        return Ok(Found::Use(compiler.clone()));
    }
    let downloadable = tools.filter(|_| download_size().is_some() && can_download()).map(Path::to_path_buf);
    match (system(), downloadable) {
        (Ok(compiler), Some(tools)) if slower_than_download(&compiler) => {
            let name = name(&compiler);
            Ok(Found::Offer { tools, instead: Some((compiler, name)) })
        }
        (Ok(compiler), _) => Ok(Found::Use(compiler)),
        (Err(_), _) if managed.is_some() => Ok(Found::Use(managed.unwrap())),
        (Err(_), Some(tools)) => {
            let instead = earlier_zig(Some(&tools)).map(|zig| (zig, "the Zig it downloaded before".to_owned()));
            Ok(Found::Offer { tools, instead })
        }
        (Err(error), None) => earlier_zig(tools).map(Found::Use).ok_or_else(|| match tools {
            Some(_) if download_size().is_some() => format!("UprisingHack needs curl or wget to download {}. {error}.", download_name()),
            _ => format!("Recompiling needs a C compiler: {error}."),
        }),
    }
}

/// is it GCC or Zig, on Windows, where LLVM-MinGW's Clang recompiles faster
fn slower_than_download(compiler: &Compiler) -> bool {
    cfg!(windows) && !matches!(kind(compiler), Kind::Clang)
}

/// which compiler it is, by its name and what it says its version is
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Zig,
    Gcc,
    Clang,
    Other,
}

fn kind(compiler: &Compiler) -> Kind {
    if compiler.program.file_stem().is_some_and(|stem| stem.eq_ignore_ascii_case("zig")) {
        return Kind::Zig;
    }
    let version = hidden(&compiler.program).args(&compiler.leading).arg("--version").stderr(Stdio::null()).output();
    let version = version.map(|output| String::from_utf8_lossy(&output.stdout).into_owned()).unwrap_or_default();
    if version.contains("Free Software Foundation") {
        Kind::Gcc
    } else if version.contains("clang") {
        Kind::Clang
    } else {
        Kind::Other
    }
}

/// what the player knows the compiler as, for the download offer
fn name(compiler: &Compiler) -> String {
    match kind(compiler) {
        Kind::Zig => "Zig".to_owned(),
        Kind::Gcc => "GCC".to_owned(),
        Kind::Clang => "Clang".to_owned(),
        Kind::Other => compiler.program.file_stem().map_or_else(|| compiler.describe(), |stem| stem.to_string_lossy().into_owned()),
    }
}

/// The Zig that Windows builds before LLVM-MinGW downloaded into the tools directory, for when
/// LLVM-MinGW can't be downloaded (no curl or wget).
/// It is a release UprisingHack chose and has recompiled with, so it only has to run: a test build
/// makes Zig compile its MinGW runtime first, which held the Setup Screen on "Looking for a C
/// compiler" for most of a minute when Zig's cache was cold. The recompile builds that runtime anyway.
#[cfg(not(windows))]
pub fn earlier_zig(_tools: Option<&Path>) -> Option<Compiler> {
    None
}

#[cfg(windows)]
pub fn earlier_zig(tools: Option<&Path>) -> Option<Compiler> {
    let local_tools = std::env::var_os("LOCALAPPDATA")
        .filter(|dir| !dir.is_empty())
        .map(|dir| PathBuf::from(dir).join(crate::app_dir::NAME).join("tools"));
    let zig = format!("zig-{VERSION}/zig.exe");
    let active = tools.map(|tools| tools.join(&zig));
    let local = local_tools.filter(|local| Some(local.as_path()) != tools).map(|tools| tools.join(&zig));
    [active, local]
        .into_iter()
        .flatten()
        .filter(|program| program.is_file())
        .map(|program| Compiler::new(program, &["cc"]))
        .find(Compiler::runs)
        .map(|compiler| compiler.optimizing(Optimization::O1))
}

/// the list of mirrors the Zig project asks tools to download from, b4 ziglang.org itself
const MIRRORS: &str = "https://ziglang.org/download/community-mirrors.txt";

/// a release's archive for one system, like ziglang.org/download/index.json gives it
struct Archive {
    name: &'static str,
    size: u64,
    sha256: &'static str,
}

/// The managed archive for the current platform.
fn archive() -> Option<Archive> {
    let (name, size, sha256) = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => ("zig-x86_64-linux-0.17.0.tar.xz", 57_332_648, "1cbe9df9f27e6b78d14ccbca43b6703a404ef79ef1c463de901d7f088d4e2026"),
        ("linux", "aarch64") => ("zig-aarch64-linux-0.17.0.tar.xz", 52_877_280, "9e8d11661d4ae3bd57702a3832781e23ad151dde5798e16a5ccd503f65234ff8"),
        ("windows", "x86_64") => ("llvm-mingw-20261117-ucrt-x86_64.zip", 191_082_415, "4d002e330a0f703625aa5ccbc37e96f8f824413e163bfc7336774aabd2c3a412"),
        ("windows", "aarch64") => ("llvm-mingw-20261117-ucrt-aarch64.zip", 186_213_427, "c7f56de1d7aca15196c19083a799205390397b8b87a825aec3485e1e4f3c2cdd"),
        ("macos", "x86_64") => ("zig-x86_64-macos-0.17.0.tar.xz", 59_317_572, "4f9a1c5269aa17ebda5e6d3c2b89d6cbf36f7d2b22a0306e9ab98f25f95529c6"),
        ("macos", "aarch64") => ("zig-aarch64-macos-0.17.0.tar.xz", 53_985_220, "b607e9b9234790a008116ae5bdb71c6243b84b9fb42a53a9e70fde41c06c536a"),
        _ => return None,
    };
    Some(Archive { name, size, sha256 })
}

/// how many bytes the download is, none when there's nothing to download for this system
pub fn download_size() -> Option<u64> {
    archive().map(|archive| archive.size)
}

/// where UprisingHack keeps the tools it downloads: beside it when portable, the local app data on Windows (doesn't roam w/ the user), the data folder elsewhere
pub fn tools_dir(data_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(root) = crate::app_dir::portable() {
        Some(root.join("tools"))
    } else if cfg!(windows) {
        let local = std::env::var_os("LOCALAPPDATA").filter(|dir| !dir.is_empty())?;
        Some(crate::app_dir::in_place(Path::new(&local)).join("tools"))
    } else {
        data_dir.map(|dir| dir.join("tools"))
    }
}

fn folder(tools: &Path) -> PathBuf {
    let package = if cfg!(windows) { format!("llvm-mingw-{LLVM_MINGW_VERSION}") } else { format!("zig-{VERSION}") };
    tools.join(package)
}

/// the compiler, when it's been downloaded into tools
/// it compiles at -O1, faster than -O2 (a lot w/ LLVM-MinGW's clang, ~20% w/ Zig) w/ the same frame times on Kid Icarus
pub fn installed(tools: &Path) -> Option<Compiler> {
    let program = folder(tools).join(if cfg!(windows) { "bin/clang.exe" } else { "zig" });
    if !program.is_file() {
        return None;
    }
    let compiler = if cfg!(windows) { Compiler::new(program, &[]) } else { Compiler::new(program, &["cc"]) };
    Some(compiler.optimizing(Optimization::O1))
}

/// the program downloads go thru, curl, which Linux, macOS and Windows 10+ mostly have, or else wget, some Linux systems have that instead,
/// or Windows itself w/ neither around, like under Wine
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Fetcher {
    Curl,
    Wget,
    #[cfg(windows)]
    Windows,
}

impl Fetcher {
    pub(crate) fn find() -> Option<Fetcher> {
        let runs = |program: &str| {
            hidden(program).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|status| status.success())
        };
        let found = [Fetcher::Curl, Fetcher::Wget].into_iter().find(|fetcher| runs(fetcher.program()));
        #[cfg(windows)]
        let found = found.or(Some(Fetcher::Windows));
        found
    }

    fn program(self) -> &'static str {
        match self {
            Fetcher::Curl => "curl",
            Fetcher::Wget => "wget",
            #[cfg(windows)]
            Fetcher::Windows => "WinHTTP",
        }
    }

    /// a command downloading url to path, or to its output w/o one, giving up after seconds
    fn command(self, url: &str, path: Option<&Path>, seconds: u32) -> Command {
        let mut command = hidden(self.program());
        match self {
            Fetcher::Curl => {
                command.args(["-fL", "--silent", "--show-error", "--connect-timeout", "20", "--max-time", &seconds.to_string()]);
                if let Some(path) = path {
                    command.arg("-o").arg(path);
                }
            }
            // wget has no limit on the whole download, a stall ends it
            Fetcher::Wget => {
                command.args(["--quiet", "--timeout=20", &format!("--read-timeout={}", seconds.min(60)), "-O"]);
                match path {
                    Some(path) => command.arg(path),
                    None => command.arg("-"),
                };
            }
            #[cfg(windows)]
            Fetcher::Windows => unreachable!("Windows downloads without a program"),
        }
        command.arg(url);
        command
    }

    /// what is at url, none when it can't be had
    pub(crate) fn bytes(self, url: &str) -> Option<Vec<u8>> {
        #[cfg(windows)]
        if self == Fetcher::Windows {
            let mut all = Vec::new();
            let taken = crate::winhttp::get(url, &mut |bytes| {
                all.extend_from_slice(bytes);
                Ok(())
            });
            return taken.is_ok().then_some(all);
        }
        let output = self.command(url, None, 30).stderr(Stdio::null()).output().ok()?;
        output.status.success().then_some(output.stdout)
    }
}

/// a command for program that opens no console window over the game on Windows
fn hidden(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    recomp3ds::compile::hide_window(&mut command);
    command
}

/// Whether the compiler can be downloaded: with curl or wget, or by Windows itself.
pub fn can_download() -> bool {
    Fetcher::find().is_some()
}

/// Download and verify the compiler archive before unpacking it.
pub fn download(tools: &Path, progress: &dyn Fn(f32), cancel: &AtomicBool) -> Result<Compiler, String> {
    let archive = archive().ok_or("UprisingHack has no compiler to download for this system")?;
    let fetcher = Fetcher::find().ok_or("UprisingHack downloads with curl or wget, and this computer has neither")?;
    std::fs::create_dir_all(tools).map_err(|error| format!("could not create {}, {error}", tools.display()))?;
    let partial = tools.join(format!("{}.part", archive.name));
    let sources = if cfg!(windows) {
        vec![format!("https://github.com/mstorsjo/llvm-mingw/releases/download/{LLVM_MINGW_VERSION}")]
    } else {
        let mut sources = mirrors(fetcher);
        sources.push(format!("https://ziglang.org/download/{VERSION}"));
        sources
    };
    let name = download_name();
    let mut last = String::new();
    for source in sources {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let url = format!("{}/{}", source.trim_end_matches('/'), archive.name);
        log::info!("downloading {name} from {url}");
        match fetch(fetcher, &url, &partial, archive.size, progress, cancel).and_then(|()| verify(&partial, &archive)) {
            Ok(()) => {
                let unpacked = unpack(&partial, tools);
                let _ = std::fs::remove_file(&partial);
                unpacked?;
                return installed(tools).ok_or_else(|| format!("{name} was unpacked but its compiler is missing"));
            }
            Err(error) => {
                log::warn!("{name} from {url}: {error}");
                last = error;
            }
        }
    }
    let _ = std::fs::remove_file(&partial);
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".to_owned());
    }
    Err(format!("could not download {name}: {last}"))
}

/// the mirrors the Zig project lists, in a random order, none when the list can't be had
fn mirrors(fetcher: Fetcher) -> Vec<String> {
    let listed = fetcher.bytes(MIRRORS).unwrap_or_default();
    let mut mirrors: Vec<String> = String::from_utf8_lossy(&listed).lines().map(str::trim).filter(|line| line.starts_with("https://")).map(str::to_owned).collect();
    // a shuffle seeded by the clock, so the downloads spread over them
    let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |time| time.as_nanos() as u64) | 1;
    for i in (1..mirrors.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        mirrors.swap(i, (seed % (i as u64 + 1)) as usize);
    }
    mirrors
}

/// downloads url to path, following how much of size arrived
pub(crate) fn fetch(fetcher: Fetcher, url: &str, path: &Path, size: u64, progress: &dyn Fn(f32), cancel: &AtomicBool) -> Result<(), String> {
    let _ = std::fs::remove_file(path);
    #[cfg(windows)]
    if fetcher == Fetcher::Windows {
        let mut file = std::fs::File::create(path).map_err(|error| error.to_string())?;
        let mut arrived = 0;
        return crate::winhttp::get(url, &mut |bytes| {
            if cancel.load(Ordering::Relaxed) {
                return Err("cancelled".to_owned());
            }
            arrived += bytes.len() as u64;
            progress((arrived as f32 / size as f32).min(1.0));
            std::io::Write::write_all(&mut file, bytes).map_err(|error| error.to_string())
        });
    }
    let mut child = fetcher
        .command(url, Some(path), 1800)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("{} could not start, {error}", fetcher.program()))?;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("cancelled".to_owned());
        }
        let arrived = std::fs::metadata(path).map_or(0, |metadata| metadata.len());
        progress((arrived as f32 / size as f32).min(1.0));
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => {
                let mut error = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = std::io::Read::read_to_string(&mut stderr, &mut error);
                }
                return Err(error.trim().to_owned());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(250)),
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// is the archive at path the one Zakuro knows, by its size and its SHA256
fn verify(path: &Path, archive: &Archive) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let size = file.metadata().map_err(|error| error.to_string())?.len();
    if size != archive.size {
        return Err(format!("{size} bytes arrived, not {}", archive.size));
    }
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).map_err(|error| error.to_string())?;
    let hash: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    if hash != archive.sha256 {
        return Err(format!("its SHA-256 is {hash}, not the one UprisingHack knows"));
    }
    Ok(())
}

/// unpacks the archive into its folder in tools, the zip Windows gets by hand and the others w/ tar
/// The archive holds one folder, which is moved into place after extraction.
fn unpack(archive: &Path, tools: &Path) -> Result<(), String> {
    let mut staging = folder(tools).into_os_string();
    staging.push(".unpacking");
    let staging = PathBuf::from(staging);
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|error| error.to_string())?;
    if let Err(error) = extract(archive, &staging) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("could not unpack {}, {error}", download_name()));
    }
    let inner = std::fs::read_dir(&staging)
        .map_err(|error| error.to_string())?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .find(|path| path.is_dir())
        .ok_or("the archive held no folder")?;
    let target = folder(tools);
    let _ = std::fs::remove_dir_all(&target);
    std::fs::rename(&inner, &target).map_err(|error| error.to_string())?;
    let _ = std::fs::remove_dir_all(&staging);
    Ok(())
}

#[cfg(windows)]
fn extract(archive: &Path, dir: &Path) -> Result<(), String> {
    crate::unzip::unzip(archive, dir)
}

#[cfg(not(windows))]
fn extract(archive: &Path, dir: &Path) -> Result<(), String> {
    match hidden("tar").arg("-xJf").arg(archive).arg("-C").arg(dir).status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("tar failed, {status}")),
        Err(error) => Err(format!("tar could not start, {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_archive_is_named_for_the_release() {
        let archive = archive().expect("a compiler archive for the test platform");
        assert!(archive.name.contains(if cfg!(windows) { LLVM_MINGW_VERSION } else { VERSION }));
        assert_eq!(archive.sha256.len(), 64);
    }

    #[test]
    fn a_downloaded_compiler_is_selected() {
        let tools = std::env::temp_dir().join(format!("zakuro-compiler-{}", std::process::id()));
        assert!(installed(&tools).is_none());
        let program = folder(&tools).join(if cfg!(windows) { "bin/clang.exe" } else { "zig" });
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, b"").unwrap();
        let expected = if cfg!(windows) { Compiler::new(&program, &[]) } else { Compiler::new(&program, &["cc"]) }.optimizing(Optimization::O1);
        assert_eq!(installed(&tools), Some(expected));
        std::fs::remove_dir_all(tools).unwrap();
    }

    #[test]
    fn wget_writes_where_curl_would() {
        let args = |command: Command| command.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect::<Vec<_>>();
        let curl = args(Fetcher::Curl.command("https://x/z", Some(Path::new("/t/z.part")), 1800));
        assert!(curl.windows(2).any(|pair| pair == ["-o", "/t/z.part"]) && curl.last().map(String::as_str) == Some("https://x/z"));
        let wget = args(Fetcher::Wget.command("https://x/z", Some(Path::new("/t/z.part")), 1800));
        assert!(wget.windows(2).any(|pair| pair == ["-O", "/t/z.part"]) && wget.last().map(String::as_str) == Some("https://x/z"));
        assert!(args(Fetcher::Wget.command("https://x/list", None, 30)).windows(2).any(|pair| pair == ["-O", "-"]));
    }

    #[test]
    fn an_archive_of_the_wrong_size_or_hash_is_turned_down() {
        let path = std::env::temp_dir().join(format!("zakuro-zig-archive-{}", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        let wrong_size = Archive { name: "x", size: 4, sha256: "" };
        assert!(verify(&path, &wrong_size).unwrap_err().contains("3 bytes arrived"));
        let wrong_hash = Archive { name: "x", size: 3, sha256: "00" };
        assert!(verify(&path, &wrong_hash).unwrap_err().contains("SHA-256"));
        let right = Archive { name: "x", size: 3, sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad" };
        assert!(verify(&path, &right).is_ok());
        std::fs::remove_file(path).unwrap();
    }
}
