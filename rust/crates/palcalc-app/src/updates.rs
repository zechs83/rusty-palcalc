//! Help > Check for Updates. Only runs when it's clicked: nothing here is automatic.
//!
//! [`check`] reads the releases on GitHub. If the user then chooses to update,
//! [`download`] gets this system's file and compares it with the release's
//! `SHA256SUMS.txt`, and [`install`] swaps the program: the new one is written beside the
//! old one and has to pass its own self-check before it takes the name. The old one stays
//! until the new one starts ([`remove_old_program`]). `data/` isn't touched.
//!
//! The web part is the system's `curl` program (Windows 10 and later have it), so the app
//! needs no networking code of its own. The original only compares with the newest full
//! release and opens its page; it doesn't see pre-releases.

use std::cmp::Ordering;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use serde::Deserialize;

use crate::about::REPO_URL;

const RELEASES_API: &str =
    "https://api.github.com/repos/zechs83/rusty-palcalc/releases?per_page=30";
/// In every download, so its folder is one [`install`] may change. A copy built from
/// source, or put somewhere by a package, doesn't have it.
const DOWNLOAD_MARK: &str = "RUSTY-PALCALC.txt";
/// Far more than the program needs. Stops a wrong answer from filling the memory.
const LARGEST_FILE: u64 = 400 * 1024 * 1024;

pub type Fetch = Arc<dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync>;
pub type OnProgram = Arc<dyn Fn(&Path) -> Result<(), String> + Send + Sync>;

/// What updating needs from the computer. Tests give made-up ones.
#[derive(Clone)]
pub struct System {
    /// The running program. Read at startup: on Linux its own path changes once the file
    /// is renamed.
    pub program: PathBuf,
    /// Gets a web address.
    pub fetch: Fetch,
    /// Checks that a program runs here.
    pub try_program: OnProgram,
    /// Starts a program and leaves it running.
    pub start_program: OnProgram,
}

impl System {
    pub fn for_this_computer() -> System {
        System {
            program: std::env::current_exe().unwrap_or_default(),
            fetch: Arc::new(curl),
            try_program: Arc::new(|program| {
                let done = quiet(Command::new(program).arg("--self-check")).output();
                match done {
                    Ok(out) if out.status.success() => Ok(()),
                    Ok(out) => Err(format!("Its self-check failed ({}).", out.status)),
                    Err(e) => Err(format!("It didn't start: {e}")),
                }
            }),
            start_program: Arc::new(|program| {
                let started = Command::new(program).spawn();
                started.map(drop).map_err(|e| e.to_string())
            }),
        }
    }

    /// Reaches nothing and changes nothing.
    pub fn none() -> System {
        System {
            program: PathBuf::new(),
            fetch: Arc::new(|_| Err("No internet here.".into())),
            try_program: Arc::new(|_| Err("No program here.".into())),
            start_program: Arc::new(|_| Err("No program here.".into())),
        }
    }

    /// Whether the program can be replaced here: only a copy unpacked from a download.
    pub fn can_install(&self) -> bool {
        self.program.is_file()
            && std::env::var_os("APPIMAGE").is_none()
            && self
                .program
                .parent()
                .is_some_and(|folder| folder.join(DOWNLOAD_MARK).is_file())
    }
}

/// Keeps a console window from flashing up on Windows.
fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn curl(url: &str) -> Result<Vec<u8>, String> {
    // Windows' own, not another program of that name beside ours.
    #[cfg(windows)]
    let curl = std::env::var_os("SystemRoot").map_or_else(
        || PathBuf::from("curl"),
        |root| Path::new(&root).join("System32").join("curl.exe"),
    );
    #[cfg(not(windows))]
    let curl = "curl";
    let largest = LARGEST_FILE.to_string();
    let out = quiet(Command::new(curl).args([
        // (first, so the user's own curl settings don't change anything)
        "--disable",
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--connect-timeout",
        "20",
        "--max-time",
        "900",
        "--max-filesize",
        &largest,
        "--user-agent",
        "rusty-palcalc",
        url,
    ]))
    .output()
    .map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => {
            "This needs the curl program, which isn't on this computer.".to_owned()
        }
        _ => format!("The curl program didn't start: {e}"),
    })?;
    if out.status.success() {
        return Ok(out.stdout);
    }
    let detail = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    log::warn!("curl {}: {detail}", out.status);
    Err(match out.status.code() {
        Some(5..=7 | 28 | 35 | 52 | 56) => {
            "GitHub couldn't be reached. Check your internet connection and try again.".into()
        }
        Some(22) => "GitHub answered with an error. Try again in a while.".into(),
        _ => format!("GitHub couldn't be reached. {detail}"),
    })
}

/// A version as semver.org orders them. `None` for anything else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    numbers: [u64; 3],
    /// The parts after `-`, as in `beta.7`. Empty for a full release.
    pre: Vec<String>,
}

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let text = text.split_once('+').map_or(text, |(before, _)| before);
        let (numbers, pre) = match text.split_once('-') {
            Some((numbers, pre)) => (numbers, pre.split('.').map(str::to_owned).collect()),
            None => (text, Vec::new()),
        };
        let numbers: Vec<u64> = numbers
            .split('.')
            .map(|n| n.parse().ok())
            .collect::<Option<_>>()?;
        Some(Version {
            numbers: numbers.try_into().ok()?,
            pre,
        })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Version) -> Ordering {
        let part = |a: &String, b: &String| match (a.parse::<u64>(), b.parse::<u64>()) {
            (Ok(a), Ok(b)) => a.cmp(&b),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => a.cmp(b),
        };
        self.numbers.cmp(&other.numbers).then_with(|| {
            match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self
                    .pre
                    .iter()
                    .zip(&other.pre)
                    .map(|(a, b)| part(a, b))
                    .find(|o| o.is_ne())
                    .unwrap_or(self.pre.len().cmp(&other.pre.len())),
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Version) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
}

/// A newer version on GitHub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Without the `v`.
    pub version: String,
    /// What changed, as plain text.
    pub notes: String,
    /// Its page on GitHub.
    pub page: String,
    /// `None` while GitHub is still building the downloads.
    files: Option<Files>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Files {
    name: String,
    archive: String,
    sums: String,
}

impl Release {
    pub fn has_files(&self) -> bool {
        self.files.is_some()
    }
}

/// This system's file in a release (see `release-rusty-palcalc.yml`).
fn archive_name(version: &str) -> String {
    if cfg!(windows) {
        format!("rusty-palcalc-{version}-windows-x86_64.zip")
    } else {
        format!("rusty-palcalc-{version}-linux-x86_64.tar.gz")
    }
}

/// The newest release after `current`, or `None` when there's none. A full release is
/// only offered other full releases; a pre-release is offered both.
pub fn check(fetch: &Fetch, current: &str) -> Result<Option<Release>, String> {
    let answer = fetch(RELEASES_API)?;
    let releases: Vec<ApiRelease> = serde_json::from_slice(&answer).map_err(|e| {
        log::warn!("The release list couldn't be read: {e}");
        "GitHub's answer couldn't be read.".to_owned()
    })?;
    let current = Version::parse(current).ok_or("This copy has no version number.")?;
    let newest = releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| Some((Version::parse(&r.tag_name)?, r)))
        .filter(|(v, r)| !current.pre.is_empty() || (v.pre.is_empty() && !r.prerelease))
        .max_by(|(a, _), (b, _)| a.cmp(b));
    Ok(newest.filter(|(v, _)| *v > current).map(|(_, r)| {
        let version = r.tag_name.trim_start_matches('v').to_owned();
        let name = archive_name(&version);
        // Only files of this very release.
        let from = format!("{REPO_URL}/releases/download/{}/", r.tag_name);
        let url = |name: &str| {
            let asset = r.assets.iter().find(|a| a.name == name)?;
            let url = &asset.browser_download_url;
            url.starts_with(&from).then(|| url.clone())
        };
        Release {
            files: (|| {
                Some(Files {
                    archive: url(&name)?,
                    sums: url("SHA256SUMS.txt")?,
                    name: name.clone(),
                })
            })(),
            notes: plain_notes(r.body.as_deref().unwrap_or_default()),
            page: format!("{REPO_URL}/releases/tag/{}", r.tag_name),
            version,
        }
    }))
}

/// The release notes without Markdown's signs.
fn plain_notes(markdown: &str) -> String {
    let lines: Vec<String> = markdown
        .lines()
        .map(|line| {
            let line = line.trim_end().replace("**", "").replace('`', "");
            if let Some(item) = line.strip_prefix("- ") {
                format!("• {item}")
            } else {
                line.trim_start_matches('#').trim_start().to_owned()
            }
        })
        .collect();
    lines.join("\n").trim().to_owned()
}

/// This system's file of `release`, checked against its checksum.
pub fn download(fetch: &Fetch, release: &Release) -> Result<Vec<u8>, String> {
    let files = release
        .files
        .as_ref()
        .ok_or("This version's downloads aren't ready yet.")?;
    let sums = fetch(&files.sums)?;
    let sums = String::from_utf8_lossy(&sums);
    // "<hash>  <name>", as sha256sum writes it.
    let want = sums
        .lines()
        .filter_map(|line| line.split_once(char::is_whitespace))
        .find(|(_, name)| name.trim_start_matches([' ', '*']) == files.name)
        .ok_or("The release has no checksum for this download.")?
        .0;
    let archive = fetch(&files.archive)?;
    if !sha256(&archive).eq_ignore_ascii_case(want) {
        return Err("The download is damaged: its checksum is wrong.".into());
    }
    Ok(archive)
}

/// Puts the program from `archive` in place of the running one. On an error the old
/// program is still there under its own name.
pub fn install(system: &System, archive: &[u8]) -> Result<(), String> {
    let program = &system.program;
    let folder = program.parent().ok_or("The program's folder is unknown.")?;
    let files = unpack(archive).map_err(|e| format!("The download couldn't be unpacked: {e}"))?;
    let ours = |name: &str| name == "rusty-palcalc" || name == "rusty-palcalc.exe";
    let (_, bytes) = files
        .iter()
        .find(|(name, _)| ours(name))
        .ok_or("The download has no program in it.")?;
    let (new, old) = (beside(program, "new"), beside(program, "before-update"));
    let result = write_program(&new, bytes)
        .map_err(|e| format!("The program's folder can't be written to: {e}"))
        .and_then(|()| {
            (system.try_program)(&new)
                .map_err(|e| format!("The new version doesn't run on this computer. {e}"))
        })
        .and_then(|()| {
            swap(program, &new, &old).map_err(|e| format!("The program couldn't be replaced: {e}"))
        });
    if let Err(error) = result {
        let _ = std::fs::remove_file(&new);
        return Err(error);
    }
    // The README and license texts. The program works without them.
    for (name, bytes) in files.iter().filter(|(name, _)| name.ends_with(".txt")) {
        if let Err(e) = std::fs::write(folder.join(name), bytes) {
            log::warn!("{name} wasn't updated: {e}");
        }
    }
    Ok(())
}

/// `rusty-palcalc-before-update.exe` for `rusty-palcalc.exe`.
fn beside(program: &Path, what: &str) -> PathBuf {
    let stem = program.file_stem().unwrap_or_default().to_string_lossy();
    let mut name = format!("{stem}-{what}");
    if let Some(extension) = program.extension() {
        name = format!("{name}.{}", extension.to_string_lossy());
    }
    program.with_file_name(name)
}

fn write_program(path: &Path, bytes: &[u8]) -> io::Result<()> {
    std::fs::write(path, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

fn swap(program: &Path, new: &Path, old: &Path) -> io::Result<()> {
    // Left over from an update whose new version was never started.
    if old.exists() {
        std::fs::remove_file(old)?;
    }
    std::fs::rename(program, old)?;
    std::fs::rename(new, program).inspect_err(|_| {
        if let Err(e) = std::fs::rename(old, program) {
            log::error!("The old program couldn't be put back: {e}");
        }
    })
}

/// The new version is running, so the one it replaced can go. Windows only lets it go
/// once that one has closed.
pub fn remove_old_program(program: &Path) {
    let old = beside(program, "before-update");
    if !old.is_file() {
        return;
    }
    std::thread::spawn(move || {
        for _ in 0..20 {
            match std::fs::remove_file(&old) {
                Ok(()) => return log::info!("Removed the version before this one"),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(500)),
            }
        }
        log::warn!("{} couldn't be removed", old.display());
    });
}

/// The files directly in the archive's one folder, by name.
fn unpack(archive: &[u8]) -> io::Result<Vec<(String, Vec<u8>)>> {
    if archive.starts_with(b"PK") {
        return unzip(archive);
    }
    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(archive)
        .take(LARGEST_FILE)
        .read_to_end(&mut tar)?;
    untar(&tar)
}

/// The name of a file in the archive's folder. `None` for anything deeper.
fn file_name(path: &str) -> Option<String> {
    let (_, name) = path.split_once('/')?;
    let plain = !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "..";
    plain.then(|| name.to_owned())
}

fn unzip(archive: &[u8]) -> io::Result<Vec<(String, Vec<u8>)>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive))?;
    let mut files = Vec::new();
    for i in 0..zip.len() {
        let file = zip.by_index(i)?;
        let name = file.name()?;
        let Some(name) = file_name(&name).filter(|_| file.is_file()) else {
            continue;
        };
        let mut bytes = Vec::new();
        file.take(LARGEST_FILE).read_to_end(&mut bytes)?;
        files.push((name, bytes));
    }
    Ok(files)
}

/// Reads the plain tar files GNU tar writes: a 512-byte header for each file, then its
/// bytes padded to 512.
fn untar(tar: &[u8]) -> io::Result<Vec<(String, Vec<u8>)>> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "damaged tar file");
    let text = |bytes: &[u8]| {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end]).trim().to_owned()
    };
    let mut files = Vec::new();
    let mut at = 0;
    while let Some(header) = tar.get(at..at + 512) {
        if header.iter().all(|&b| b == 0) {
            break;
        }
        let size = usize::from_str_radix(&text(&header[124..136]), 8).map_err(|_| bad())?;
        let start = at + 512;
        let end = start.checked_add(size).ok_or_else(bad)?;
        let bytes = tar.get(start..end).ok_or_else(bad)?;
        // '0' is an ordinary file.
        if matches!(header[156], b'0' | 0)
            && let Some(name) = file_name(&text(&header[..100]))
        {
            files.push((name, bytes.to_vec()));
        }
        at = end.next_multiple_of(512);
    }
    Ok(files)
}

/// SHA-256 (FIPS 180-4), in hex.
pub fn sha256(data: &[u8]) -> String {
    // The first 32 bits of the fractions of the cube and square roots of the first primes.
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut block = |chunk: &[u8; 64]| {
        let mut w = [0u32; 64];
        for (w, bytes) in w.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *w = u32::from_be_bytes(*bytes);
        }
        for i in 16..64 {
            let (a, b) = (w[i - 15], w[i - 2]);
            let s0 = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
            let s1 = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            v.rotate_right(1);
            v[4] = v[4].wrapping_add(t1);
            v[0] = t1.wrapping_add(s0).wrapping_add(maj);
        }
        for (h, v) in h.iter_mut().zip(v) {
            *h = h.wrapping_add(v);
        }
    };
    let (whole, rest) = data.as_chunks::<64>();
    whole.iter().for_each(&mut block);
    let mut end = rest.to_vec();
    end.push(0x80);
    while end.len() % 64 != 56 {
        end.push(0);
    }
    end.extend((data.len() as u64 * 8).to_be_bytes());
    end.as_chunks::<64>().0.iter().for_each(&mut block);
    h.iter().map(|part| format!("{part:08x}")).collect()
}

/// What the window over the app shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Checking,
    UpToDate,
    Found(Release),
    Downloading(Release),
    Installing(Release),
    Installed(Release),
    Failed { error: String, page: String },
}

impl Phase {
    /// Downloading or installing `release` didn't work.
    pub fn not_updated(release: Release, error: &str) -> Phase {
        Phase::Failed {
            error: format!("{error} Nothing was changed."),
            page: release.page,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    pub message: String,
    /// What changed in the new version.
    pub notes: String,
    /// Red: it didn't work.
    pub failed: bool,
    /// Empty when there's no page to open.
    pub page: String,
    pub can_update: bool,
    pub can_restart: bool,
    /// "Not now", "Cancel", "Later", or "Close". Empty while the program is swapped.
    pub close: &'static str,
}

/// `busy`: a search is running or waiting, which the update would end.
pub fn view(phase: &Phase, current: &str, can_install: bool, busy: bool) -> View {
    match phase {
        Phase::Checking => View {
            message: "Asking GitHub for the newest version…".into(),
            close: "Cancel",
            ..View::default()
        },
        Phase::UpToDate => View {
            message: format!("You have the newest version, {current}."),
            close: "Close",
            ..View::default()
        },
        Phase::Found(release) => {
            let mut message = format!(
                "Version {} is available. You have {current}.",
                release.version
            );
            let why_not = if !release.has_files() {
                "Its downloads aren't ready yet. Try again in a while."
            } else if !can_install {
                "This copy can't update itself. Get the new version from the download page."
            } else if busy {
                "Finish or cancel your searches to update."
            } else {
                "Updating downloads it from GitHub and replaces this program. Your settings, Target Pals, presets, and saved paths stay."
            };
            message.push(' ');
            message.push_str(why_not);
            View {
                message,
                notes: release.notes.clone(),
                page: release.page.clone(),
                can_update: release.has_files() && can_install && !busy,
                close: "Not now",
                ..View::default()
            }
        }
        Phase::Downloading(release) => View {
            message: format!("Downloading version {}…", release.version),
            notes: release.notes.clone(),
            close: "Cancel",
            ..View::default()
        },
        Phase::Installing(release) => View {
            message: format!("Installing version {}…", release.version),
            notes: release.notes.clone(),
            ..View::default()
        },
        Phase::Installed(release) => View {
            message: format!(
                "Version {} is installed. It opens the next time you start Rusty PalCalc.",
                release.version
            ),
            notes: release.notes.clone(),
            can_restart: true,
            close: "Later",
            ..View::default()
        },
        Phase::Failed { error, page } => View {
            message: error.clone(),
            failed: true,
            page: page.clone(),
            close: "Close",
            ..View::default()
        },
    }
}

/// Where to look when the check itself failed.
pub fn releases_page() -> String {
    format!("{REPO_URL}/releases")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::Mutex;

    fn api(tags: &[(&str, bool)]) -> Vec<u8> {
        let releases: Vec<serde_json::Value> = tags
            .iter()
            .map(|(tag, pre)| {
                let version = tag.trim_start_matches('v');
                let asset = |name: String| {
                    serde_json::json!({
                        "browser_download_url": format!("{REPO_URL}/releases/download/{tag}/{name}"),
                        "name": name,
                    })
                };
                serde_json::json!({
                    "tag_name": tag, "draft": false, "prerelease": pre,
                    "body": "- **New.** A `thing`.\r\n- Fixed.\r\n",
                    "assets": [asset(archive_name(version)), asset("SHA256SUMS.txt".into())],
                })
            })
            .collect();
        serde_json::to_vec(&releases).unwrap()
    }

    fn answers(list: Vec<(&'static str, Vec<u8>)>) -> Fetch {
        Arc::new(move |url| {
            let found = list.iter().find(|(end, _)| url.ends_with(end));
            found.map(|(_, a)| a.clone()).ok_or(format!("no {url}"))
        })
    }

    fn newer(tags: &[(&str, bool)], current: &str) -> Option<String> {
        let fetch = answers(vec![("per_page=30", api(tags))]);
        check(&fetch, current).unwrap().map(|r| r.version)
    }

    #[test]
    fn versions_follow_semver() {
        let order = [
            "0.1.0-alpha",
            "0.1.0-beta",
            "0.1.0-beta.2",
            "0.1.0-beta.11",
            "0.1.0-rc.1",
            "0.1.0",
            "0.1.1-beta",
            "0.1.1",
            "0.2.0",
            "0.10.0",
            "1.0.0",
        ];
        for pair in order.windows(2) {
            assert!(
                Version::parse(pair[0]) < Version::parse(pair[1]),
                "{pair:?}"
            );
        }
        assert_eq!(Version::parse("v1.2.3+build"), Version::parse("1.2.3"));
        for bad in ["", "1", "1.2", "1.2.3.4", "one.two.three", "nightly"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn finds_the_newest_release() {
        let betas = [
            ("v0.1.0-beta.9", true),
            ("v0.1.0-beta.10", true),
            ("junk", false),
        ];
        assert_eq!(newer(&betas, "0.1.0-beta.7").unwrap(), "0.1.0-beta.10");
        assert_eq!(newer(&betas, "0.1.0-beta.10"), None);
        assert_eq!(newer(&betas, "0.1.0-beta.11"), None, "never an older one");
        // A full release isn't moved to a beta.
        let both = [("v0.2.0-beta.1", true), ("v0.1.1", false)];
        assert_eq!(newer(&both, "0.1.0").unwrap(), "0.1.1");
        assert_eq!(newer(&both, "0.1.0-beta.7").unwrap(), "0.2.0-beta.1");
        assert_eq!(newer(&[], "0.1.0"), None);
        assert!(check(&answers(vec![("per_page=30", b"<html>".to_vec())]), "0.1.0").is_err());
        assert!(check(&answers(vec![]), "0.1.0").is_err());
    }

    #[test]
    fn notes_are_plain_text() {
        let fetch = answers(vec![("per_page=30", api(&[("v0.2.0", false)]))]);
        let release = check(&fetch, "0.1.0").unwrap().unwrap();
        assert_eq!(release.notes, "• New. A thing.\n• Fixed.");
        assert!(release.has_files());
        assert!(release.page.ends_with("/releases/tag/v0.2.0"));
    }

    #[test]
    fn files_from_elsewhere_are_ignored() {
        let text = String::from_utf8(api(&[("v0.2.0", false)])).unwrap();
        let text = text.replace("zechs83/rusty-palcalc/releases/download", "someone/else");
        let fetch = answers(vec![("per_page=30", text.into_bytes())]);
        assert!(!check(&fetch, "0.1.0").unwrap().unwrap().has_files());
    }

    #[test]
    fn sha256_matches_the_standard() {
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(sha256(b""), empty);
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256(b"abc"), abc);
        // Two blocks, and one that ends exactly on a block.
        let two = "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1";
        let text = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(sha256(text), two);
        let million = "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0";
        assert_eq!(sha256(&vec![b'a'; 1_000_000]), million);
    }

    fn tar_gz(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tar = Vec::new();
        for (name, bytes) in files {
            let mut header = [0u8; 512];
            header[..name.len()].copy_from_slice(name.as_bytes());
            header[124..135].copy_from_slice(format!("{:011o}", bytes.len()).as_bytes());
            header[156] = if name.ends_with('/') { b'5' } else { b'0' };
            tar.extend(header);
            tar.extend(*bytes);
            tar.resize(tar.len().next_multiple_of(512), 0);
        }
        tar.extend([0; 1024]);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(&tar).unwrap();
        gz.finish().unwrap()
    }

    fn zipped(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in files {
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    const NEW: &[(&str, &[u8])] = &[
        ("rusty-palcalc-9/rusty-palcalc", b"new program"),
        ("rusty-palcalc-9/README.txt", b"new readme"),
        ("rusty-palcalc-9/data/settings.json", b"not ours to change"),
        ("rusty-palcalc-9/..", b"outside"),
        ("outside.txt", b"outside"),
    ];

    #[test]
    fn unpacks_both_kinds() {
        for archive in [tar_gz(NEW), zipped(NEW)] {
            let files = unpack(&archive).unwrap();
            let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(names, ["rusty-palcalc", "README.txt"]);
            assert_eq!(files[0].1, b"new program");
        }
        for cut in [0, 1, 20, 60] {
            let whole = tar_gz(NEW);
            assert!(unpack(&whole[..cut]).is_err(), "{cut}");
            assert!(unpack(&zipped(NEW)[..cut.max(2)]).is_err(), "{cut}");
        }
    }

    #[test]
    fn a_wrong_checksum_is_refused() {
        let list = api(&[("v0.2.0", false)]);
        let name = archive_name("0.2.0");
        let archive = tar_gz(NEW);
        let get = |sums: String| {
            let end: &'static str = if cfg!(windows) { ".zip" } else { ".tar.gz" };
            let fetch = answers(vec![
                ("per_page=30", list.clone()),
                ("SHA256SUMS.txt", sums.into_bytes()),
                (end, archive.clone()),
            ]);
            let release = check(&fetch, "0.1.0").unwrap().unwrap();
            download(&fetch, &release)
        };
        let right = sha256(&archive);
        assert_eq!(get(format!("{right}  {name}\n")).unwrap(), archive);
        let wrong = sha256(b"something else");
        assert!(
            get(format!("{wrong}  {name}\n"))
                .unwrap_err()
                .contains("checksum")
        );
        assert!(get(format!("{right}  other.zip\n")).is_err());
    }

    /// A folder with an old program, and what `try_program` was asked to run.
    fn system(name: &str, runs: bool) -> (System, Arc<Mutex<Vec<PathBuf>>>) {
        let folder = std::env::temp_dir().join(format!("palcalc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("data")).unwrap();
        for (file, text) in [
            ("my-palcalc.exe", "old program"),
            ("README.txt", "old readme"),
            (DOWNLOAD_MARK, "license"),
            ("data/settings.json", "mine"),
        ] {
            std::fs::write(folder.join(file), text).unwrap();
        }
        let tried = Arc::new(Mutex::new(Vec::new()));
        let seen = tried.clone();
        let system = System {
            program: folder.join("my-palcalc.exe"),
            try_program: Arc::new(move |p| {
                seen.lock().unwrap().push(p.to_path_buf());
                if runs { Ok(()) } else { Err("No.".into()) }
            }),
            ..System::none()
        };
        (system, tried)
    }

    fn text(system: &System, file: &str) -> String {
        std::fs::read_to_string(system.program.with_file_name(file)).unwrap_or_default()
    }

    #[test]
    fn installs_beside_the_old_program() {
        let (system, tried) = system("install", true);
        assert!(system.can_install());
        // Twice: the second finds an old program left over.
        for _ in 0..2 {
            install(&system, &tar_gz(NEW)).unwrap();
            assert_eq!(text(&system, "my-palcalc.exe"), "new program");
            assert_eq!(text(&system, "README.txt"), "new readme");
            assert_eq!(text(&system, "data/settings.json"), "mine");
            assert!(!system.program.with_file_name("my-palcalc-new.exe").exists());
        }
        assert_eq!(text(&system, "my-palcalc-before-update.exe"), "new program");
        let tried = tried.lock().unwrap();
        assert_eq!(
            tried[0],
            system.program.with_file_name("my-palcalc-new.exe")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&system.program)
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
        }
        let old = system
            .program
            .with_file_name("my-palcalc-before-update.exe");
        remove_old_program(&system.program);
        for _ in 0..100 {
            if !old.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!old.exists());
        assert!(system.program.exists());
    }

    #[test]
    fn a_failed_install_keeps_the_old_program() {
        let (system, _) = system("keeps", false);
        let no_program: &[(&str, &[u8])] = &[("x/README.txt", b"new readme")];
        for archive in [tar_gz(NEW), tar_gz(no_program), b"junk".to_vec()] {
            assert!(install(&system, &archive).is_err());
            assert_eq!(text(&system, "my-palcalc.exe"), "old program");
            assert_eq!(text(&system, "README.txt"), "old readme");
            assert!(!system.program.with_file_name("my-palcalc-new.exe").exists());
        }
    }

    #[test]
    fn only_an_unpacked_download_updates_itself() {
        let (system, _) = system("mark", true);
        std::fs::remove_file(system.program.with_file_name(DOWNLOAD_MARK)).unwrap();
        assert!(!system.can_install());
        assert!(!System::none().can_install());
        let fetch = answers(vec![("per_page=30", api(&[("v0.2.0", false)]))]);
        let found = Phase::Found(check(&fetch, "0.1.0").unwrap().unwrap());
        assert!(view(&found, "0.1.0", true, false).can_update);
        assert!(!view(&found, "0.1.0", false, false).can_update);
        assert!(!view(&found, "0.1.0", true, true).can_update);
        assert!(view(&found, "0.1.0", false, false).page.contains("v0.2.0"));
    }
}
