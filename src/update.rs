//! Newer versions of the app: looked for on GitHub, accepted only with the maker's signature, and
//! put in place the way this copy was installed.

use crate::state::State;
use crate::theme::{self, Theme, style};
use crate::{APP_ID, settings, tool};
use rune::{El, Tx, Waker, el, icon, row, text};
use rune_update::config::UpdaterConfig;
use rune_update::engine::UpdateEngine;
use rune_update::feed::{FeedCandidate, FeedOutcome, StaticJsonFeed};
use rune_update::model::{InstallKind, LinuxPkgKind, StagePhase, TargetArch, TargetOs, TargetPlatform};
use rune_update::store::{MemoryUpdateStore, StoreData};
use rune_update::transport::{HttpRequest, HttpResponse, Transport, TransportError, UreqTransport};
use std::env;
use std::env::consts::ARCH;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Where the newest release says what it is. A build for trying updates out names its own.
pub const FEED: &str = match option_env!("PENGUIN_UPDATE_FEED") {
    Some(feed) => feed,
    None => "https://github.com/FahathShaik/penguin-notes/releases/latest/download/latest.json",
};
/// The public half of the pair that releases are signed with, in hexadecimal.
const SIGNER: &str = match option_env!("PENGUIN_UPDATE_SIGNER") {
    Some(signer) => signer,
    None => "8646245fd6bfa01ee13d5c400bc075f46a710382d30f0bb87beb36e0228232df",
};
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// The argument that has the installed program put an update in place, as the administrator.
pub const INSTALL: &str = "--install-update";
const PROGRAM: &str = "/usr/bin/penguin-notes";
const MANIFEST: &str = "latest.json";
const FILE: &str = if cfg!(windows) { "update.exe" } else { "update" };

/// How this copy of the app was installed.
#[derive(Clone, Debug, PartialEq)]
pub enum Copy {
    /// The Debian package.
    Package,
    /// The archive for Linux, copied into this folder.
    Archive(PathBuf),
    /// The installer for Windows.
    Setup,
    /// This app bundle on a Mac.
    Bundle(PathBuf),
    /// In a way only the user can repeat.
    ByHand,
}

impl Copy {
    /// None where it is not known, or another program keeps the app up to date.
    fn this() -> Option<Copy> {
        let exe = env::current_exe().ok()?;
        let folder = exe.parent()?;
        if cfg!(windows) {
            let has = |name| folder.join(name).is_file();
            return if has("unins000.exe") { Some(Copy::Setup) } else { has("LICENSES.txt").then_some(Copy::ByHand) };
        }
        if cfg!(target_os = "macos") {
            let bundle = folder.parent()?.parent().filter(|b| b.extension().is_some_and(|e| e == "app"))?;
            // One opened where it was downloaded runs from a hidden copy that cannot be written.
            let hidden = bundle.components().any(|c| c.as_os_str() == "AppTranslocation");
            return Some(if hidden || !writable(bundle.parent()?) { Copy::ByHand } else { Copy::Bundle(bundle.into()) });
        }
        if exe == Path::new(PROGRAM) {
            return Path::new("/var/lib/dpkg/info/penguin-notes.list").is_file().then_some(Copy::Package);
        }
        let prefix = folder.parent().filter(|_| folder.ends_with("bin"))?;
        let ours = prefix.join(format!("share/metainfo/{APP_ID}.metainfo.xml")).is_file() && !Path::new("/.flatpak-info").exists();
        ours.then(|| if writable(folder) { Copy::Archive(prefix.into()) } else { Copy::ByHand })
    }

    /// What the release calls the file for it.
    pub fn target(&self) -> String {
        match self {
            Copy::Package => format!("linux-{ARCH}-deb"),
            _ if cfg!(windows) => format!("windows-{ARCH}-setup"),
            _ if cfg!(target_os = "macos") => "macos-universal-dmg".into(),
            _ => format!("linux-{ARCH}-tar"),
        }
    }
}

fn writable(folder: &Path) -> bool {
    let probe = folder.join(format!(".penguin-notes-{}", std::process::id()));
    File::create(&probe).is_ok_and(|_| fs::remove_file(&probe).is_ok())
}

/// The signer as bytes, or None when this build has none and so accepts nothing.
fn signer(hex: &str) -> Option<[u8; 32]> {
    let mut bytes = [0; 32];
    if hex.len() != 64 {
        return None;
    }
    for (byte, pair) in bytes.iter_mut().zip(hex.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(bytes)
}

fn engine(signer: [u8; 32], net: Arc<dyn Transport>) -> UpdateEngine {
    let mut config = UpdaterConfig::new("Penguin Notes", VERSION);
    config.trust.ed25519_public_keys = vec![signer];
    let feed = StaticJsonFeed::new(FEED).with_expected_identity("penguin-notes", "app", "stable");
    UpdateEngine::new(config, Arc::new(feed), net, Arc::new(MemoryUpdateStore::new(StoreData::default())))
}

/// The release that is newer than this version, if there is one with a true signature.
fn newer(engine: &UpdateEngine, target: &str) -> Result<Option<Box<FeedCandidate>>, String> {
    let os = TargetOs::current().ok_or("this system has no updates")?;
    let arch = TargetArch::current().ok_or("this processor has no updates")?;
    let platform = TargetPlatform { os, arch, install: InstallKind::Linux(LinuxPkgKind::Unknown) };
    match engine.check_feed(platform, &[target]).map_err(|e| e.to_string())? {
        FeedOutcome::Available(found) if found.offer.payload.is_some() => Ok(Some(found)),
        _ => Ok(None),
    }
}

/// The network, keeping what the release said about itself: the administrator reads it again.
struct Net {
    inner: Arc<dyn Transport>,
    manifest: Mutex<Vec<u8>>,
}

impl Transport for Net {
    fn get(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let mut answer = self.inner.get(req)?;
        if req.url == FEED && answer.status == 200 {
            let mut said = Vec::new();
            answer.body.take(1 << 20).read_to_end(&mut said).map_err(|e| TransportError::Io(e.to_string()))?;
            self.manifest.lock().unwrap().clone_from(&said);
            answer.body = Box::new(std::io::Cursor::new(said));
        }
        Ok(answer)
    }
}

/// A folder with a release in it, read as if it came from the network.
pub struct Folder(pub PathBuf);

impl Transport for Folder {
    fn get(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let name = if req.url == FEED { MANIFEST } else { FILE };
        let file = File::open(self.0.join(name)).map_err(|e| TransportError::Io(e.to_string()))?;
        Ok(HttpResponse { status: 200, headers: Vec::new(), body: Box::new(file) })
    }
}

/// Copies the package in `folder` into `own`, once it is known to be a newer one with a true signature.
pub fn checked(folder: &Path, own: &Path, signer: [u8; 32]) -> Result<PathBuf, String> {
    let engine = engine(signer, Arc::new(Folder(folder.into())));
    let found = newer(&engine, &Copy::Package.target())?.ok_or("this version is not newer")?;
    let payload = found.offer.payload.as_ref().ok_or("the release has no file")?;
    engine.download_verified_payload(payload, own, "penguin-notes.deb", |_| ()).map_err(|e| e.to_string())
}

/// `penguin-notes --install-update FOLDER`, run as the administrator. The files are the user's, so
/// everything is checked anew, on a copy that no one else can change.
pub fn install_package(folder: &Path) -> Result<(), String> {
    let signer = signer(SIGNER).ok_or("this build takes no updates")?;
    let own = Path::new("/run/penguin-notes-update");
    if own.exists() {
        fs::remove_dir_all(own).map_err(|e| e.to_string())?;
    }
    let mut make = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    make.create(own).map_err(|e| format!("{}: {e}", own.display()))?;
    let done = checked(folder, own, signer).and_then(|file| {
        // It waits for another installation to end, and gets what the package newly needs.
        let mut apt = Command::new("/usr/bin/apt-get");
        apt.args(["-o", "DPkg::Lock::Timeout=120", "-y", "--no-remove", "install"]).arg(file).env("DEBIAN_FRONTEND", "noninteractive");
        succeeded(apt.status())
    });
    let _ = fs::remove_dir_all(own);
    done
}

fn succeeded(run: std::io::Result<ExitStatus>) -> Result<(), String> {
    match run {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("the installation ended with {status}")),
        Err(e) => Err(e.to_string()),
    }
}

/// Puts the archive's files over those in `prefix`, each in one step.
pub fn unpack(archive: &Path, prefix: &Path) -> Result<(), String> {
    let new = prefix.join(".penguin-notes-update");
    let said = |e: std::io::Error| e.to_string();
    let _ = fs::remove_dir_all(&new);
    fs::create_dir_all(&new).map_err(said)?;
    let tar = Command::new("tar").arg("-xzf").arg(archive).arg("--strip-components=1").arg("-C").arg(&new).status();
    // The program goes last: until then the old one is whole.
    let done = succeeded(tar).and_then(|()| ["share", "bin"].iter().try_for_each(|part| replace(&new.join(part), &prefix.join(part)).map_err(said)));
    let _ = fs::remove_dir_all(&new);
    done
}

fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return fs::rename(from, to);
    }
    fs::create_dir_all(to)?;
    fs::read_dir(from)?.try_for_each(|entry| entry.and_then(|e| replace(&e.path(), &to.join(e.file_name()))))
}

/// Puts the app on the disk image in place of `bundle`, or leaves the old one there.
pub fn swap(image: &Path, bundle: &Path) -> Result<(), String> {
    let said = |e: std::io::Error| e.to_string();
    let beside = bundle.parent().ok_or("the app has no folder")?.join(format!(".penguin-notes-{}", std::process::id()));
    let (disk, new, old) = (beside.join("disk"), beside.join("new.app"), beside.join("old.app"));
    fs::create_dir_all(&disk).map_err(said)?;
    let attach = Command::new("/usr/bin/hdiutil").args(["attach", "-nobrowse", "-readonly", "-quiet", "-mountpoint"]).arg(&disk).arg(image).status();
    let copied = succeeded(attach).and_then(|()| {
        let copied = succeeded(Command::new("/usr/bin/ditto").arg(disk.join("Penguin Notes.app")).arg(&new).status());
        let _ = Command::new("/usr/bin/hdiutil").args(["detach", "-force", "-quiet"]).arg(&disk).status();
        copied
    });
    let done = copied.and_then(|()| {
        fs::rename(bundle, &old).map_err(said)?;
        fs::rename(&new, bundle).map_err(|e| {
            let _ = fs::rename(&old, bundle);
            e.to_string()
        })
    });
    // Never the only copy left.
    if bundle.exists() {
        let _ = fs::remove_dir_all(&beside);
    }
    done
}

/// What became of the last step.
enum News {
    None,
    Found(Box<FeedCandidate>),
    Percent(u64),
    Installing,
    /// The password was not given.
    Declined,
    Installed,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Quiet,
    Looking,
    /// There is none newer than this one.
    Newest,
    Found,
    Loading(u64),
    Installing,
    Failed(String),
}

pub struct Updates {
    pub copy: Option<Copy>,
    pub stage: Stage,
    pub signer: Option<[u8; 32]>,
    pub net: Arc<dyn Transport>,
    /// Where the download goes.
    folder: PathBuf,
    found: Option<Box<FeedCandidate>>,
    kept: Arc<Net>,
    looked: Option<Instant>,
    /// The user asked, and so hears of a failure too.
    asked: bool,
    news: (Sender<News>, Receiver<News>),
}

impl Updates {
    pub fn new(folder: PathBuf) -> Updates {
        let net: Arc<dyn Transport> = Arc::new(UreqTransport::new());
        let kept = Arc::new(Net { inner: net.clone(), manifest: Mutex::default() });
        let (signer, copy) = (signer(SIGNER), Copy::this());
        Updates { copy, stage: Stage::Quiet, signer, net, folder, found: None, kept, looked: None, asked: false, news: channel() }
    }

    /// The version that can be had.
    pub fn version(&self) -> Option<&str> {
        self.found.as_ref().map(|f| f.offer.version.as_str())
    }

    /// Whether this copy can look for a newer one.
    pub fn able(&self) -> bool {
        self.copy.is_some() && self.signer.is_some()
    }

    fn busy(&self) -> bool {
        matches!(self.stage, Stage::Looking | Stage::Loading(_) | Stage::Installing)
    }

    /// Looks for a newer version, in the background.
    pub fn look(&mut self, asked: bool, waker: Option<Waker>) {
        self.asked |= asked;
        let (Some(copy), Some(signer), false) = (&self.copy, self.signer, self.busy()) else { return };
        (self.stage, self.asked, self.looked) = (Stage::Looking, asked, Some(Instant::now()));
        self.kept = Arc::new(Net { inner: self.net.clone(), manifest: Mutex::default() });
        let (net, target, news) = (self.kept.clone(), copy.target(), self.news.0.clone());
        std::thread::spawn(move || {
            let _ = news.send(match newer(&engine(signer, net), &target) {
                Ok(Some(found)) => News::Found(found),
                Ok(None) => News::None,
                Err(e) => News::Failed(e),
            });
            waker.iter().for_each(|wake| wake());
        });
    }

    /// Looks by itself once a day.
    pub fn look_daily(&mut self, waker: Option<Waker>) {
        if self.found.is_none() && self.looked.is_none_or(|at| at.elapsed() >= EVERY) {
            self.look(false, waker);
        }
    }

    /// Gets the version found and puts it in place, in the background.
    pub fn install(&mut self, waker: Option<Waker>) {
        let (Some(copy), Some(signer), Some(found), false) = (self.copy.clone(), self.signer, self.found.clone(), self.busy()) else { return };
        (self.stage, self.asked) = (Stage::Loading(0), true);
        let (net, folder, sender) = (self.kept.clone(), self.folder.clone(), self.news.0.clone());
        std::thread::spawn(move || {
            let tell = |news| {
                let _ = sender.send(news);
                waker.iter().for_each(|wake| wake());
            };
            let done = get(&engine(signer, net.clone()), &found, &net, &folder, &tell).and_then(|file| {
                tell(News::Installing);
                put(&copy, &file, &folder)
            });
            let _ = fs::remove_dir_all(&folder);
            tell(done.unwrap_or_else(News::Failed));
        });
    }
}

/// Downloads the file of `found` into `folder`, beside what the release says of it.
fn get(engine: &UpdateEngine, found: &FeedCandidate, net: &Net, folder: &Path, tell: &dyn Fn(News)) -> Result<PathBuf, String> {
    let _ = fs::remove_dir_all(folder);
    let payload = found.offer.payload.as_ref().ok_or("the release has no file")?;
    let mut last = 0;
    let file = engine.download_verified_payload(payload, folder, FILE, |phase| {
        if let StagePhase::Downloading { downloaded, total: Some(total) } = phase {
            let percent = downloaded * 100 / total.max(1);
            if percent > last {
                last = percent;
                tell(News::Percent(percent));
            }
        }
    });
    let file = file.map_err(|e| e.to_string())?;
    fs::write(folder.join(MANIFEST), &*net.manifest.lock().unwrap()).map_err(|e| e.to_string())?;
    Ok(file)
}

fn put(copy: &Copy, file: &Path, folder: &Path) -> Result<News, String> {
    match copy {
        Copy::Package => match Command::new("pkexec").arg(PROGRAM).arg(INSTALL).arg(folder).status() {
            Ok(status) if status.code() == Some(126) => return Ok(News::Declined),
            run => succeeded(run)?,
        },
        Copy::Archive(prefix) => unpack(file, prefix)?,
        Copy::Bundle(bundle) => swap(file, bundle)?,
        // It goes on once the app has closed, and opens the new one.
        Copy::Setup => {
            // The download's folder is emptied when this returns.
            let setup = env::temp_dir().join(format!("penguin-notes-setup-{}.exe", std::process::id()));
            fs::copy(file, &setup).map_err(|e| e.to_string())?;
            let args = ["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/REOPEN=1"];
            Command::new(setup).args(args).spawn().map_err(|e| e.to_string())?;
        }
        Copy::ByHand => return Err("this copy is updated by hand".into()),
    }
    Ok(News::Installed)
}

/// Starts the new version once this one has closed.
fn reopen(copy: Option<&Copy>, tx: &mut Tx) {
    let program = match copy {
        Some(Copy::Package) => PROGRAM.into(),
        Some(Copy::Archive(prefix)) => prefix.join("bin/penguin-notes"),
        Some(Copy::Setup) => return tx.quit(),
        _ => return tx.relaunch(),
    };
    // Rune would start the file this process came from, which is gone. The new one waits as Rune has it wait.
    let _ = Command::new(program).args(env::args_os().skip(1)).env("RUNE_RELAUNCH_AFTER", std::process::id().to_string()).spawn();
    tx.quit();
}

/// Takes in what happened in the background. Returns whether that shows.
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let mut changed = false;
    while let Ok(news) = s.updates.news.1.try_recv() {
        changed = true;
        s.updates.stage = match news {
            News::None => Stage::Newest,
            News::Found(found) => {
                s.updates.found = Some(found);
                Stage::Found
            }
            News::Percent(percent) => Stage::Loading(percent),
            News::Installing => Stage::Installing,
            News::Declined => Stage::Found,
            News::Failed(e) if s.updates.asked => Stage::Failed(e),
            // Without a connection nothing is wrong, and the user did not ask.
            News::Failed(_) => Stage::Quiet,
            News::Installed => {
                s.updates.found = None;
                if s.finish() {
                    reopen(s.updates.copy.as_ref(), tx);
                }
                Stage::Quiet
            }
        };
    }
    changed
}

/// Updates, or shows the page to download from.
fn go(s: &mut State, tx: &mut Tx) {
    if s.updates.copy == Some(Copy::ByHand) { whats_new(s, tx) } else { s.updates.install(s.waker()) }
}

fn whats_new(s: &mut State, tx: &mut Tx) {
    let Some(version) = s.updates.version() else { return };
    if tx.open_url(&format!("https://github.com/FahathShaik/penguin-notes/releases/tag/v{version}")).is_err() {
        s.notice = Some("Could not open the web page".into());
    }
}

fn verb(s: &State) -> &'static str {
    if s.updates.copy == Some(Copy::ByHand) { "Download" } else { "Update" }
}

/// How far it is, in words that keep their width while the number grows.
fn progress(t: &Theme, stage: &Stage) -> Option<El> {
    let said = |words: String| text(words).font(style(13.0, 500.0, 18.0)).color(t.soft);
    let line = row().h(28.0).items_center();
    match stage {
        Stage::Loading(percent) => {
            let percent = row().w(42.0).justify_end().child(said(format!("{percent} %")));
            Some(line.child(said("Downloading…".into())).child(percent))
        }
        Stage::Installing => Some(line.child(said("Installing…".into()))),
        _ => None,
    }
}

/// The button beside those of the window, once there is a newer version. The line under its arrow
/// fills while it downloads. It keeps its place all along, and is not there while the user writes.
pub fn offer(s: &State, t: &Theme) -> Option<El> {
    const LINE: f32 = 12.0;
    let version = s.updates.version()?;
    let (words, done, color) = match &s.updates.stage {
        Stage::Loading(percent) => ("Downloading the update…".to_owned(), *percent as f32 / 100.0, t.accent),
        Stage::Installing => ("Installing the update…".to_owned(), 1.0, t.accent),
        Stage::Failed(_) => ("The update did not work. Try again".to_owned(), 1.0, t.danger),
        _ => (format!("{} version {version}", if s.updates.copy == Some(Copy::ByHand) { "Download" } else { "Update to" }), 1.0, t.accent),
    };
    let line = el().size(LINE, 1.7).radius(0.85).absolute(3.0, 14.2).fill(t.track).child(el().size(LINE * done, 1.7).radius(0.85).fill(color));
    let mark = el().size(18.0, 18.0).child(icon(&theme::GET, 18.0).color(color)).child(line);
    Some(tool(t, "update", "Update").label(words.clone()).help(words).child(mark).on_press(go))
}

/// What the Settings say of the version, and more about it for a failure.
pub fn status(s: &State) -> (String, Option<String>) {
    let own = env!("CARGO_PKG_VERSION");
    match (&s.updates.stage, s.updates.version()) {
        (Stage::Failed(e), Some(_)) => ("The update did not work".into(), Some(e.clone())),
        (Stage::Failed(e), None) => ("Could not look for updates".into(), Some(e.clone())),
        (_, Some(version)) => (format!("Version {version} is out"), None),
        (Stage::Newest, None) => (format!("Version {own} is the newest"), None),
        _ => (format!("Penguin Notes {own}"), None),
    }
}

/// What the Settings offer beside it.
pub fn control(s: &State, t: &Theme) -> El {
    let line = row().gap(8.0).items_center();
    if let Some(now) = progress(t, &s.updates.stage) {
        return line.child(now);
    }
    let look = |label| settings::button(t, "look".into(), label).on_press(|s: &mut State| s.updates.look(true, s.waker()));
    let act = |label| settings::button(t, "update-now".into(), label).on_press(go);
    match (&s.updates.stage, s.updates.version()) {
        (Stage::Failed(_), Some(_)) => line.child(act("Try again")),
        (Stage::Failed(_), None) => line.child(look("Try again")),
        (_, Some(_)) => line.child(settings::button(t, "whats-new".into(), "What's new").on_press(whats_new)).child(act(verb(s))),
        (Stage::Looking, None) if s.updates.asked => line.child(text("Looking…").font(style(13.0, 500.0, 18.0)).color(t.soft)),
        (Stage::Newest, None) => line.child(look("Look again")),
        _ => line.child(look("Look for updates")),
    }
}
