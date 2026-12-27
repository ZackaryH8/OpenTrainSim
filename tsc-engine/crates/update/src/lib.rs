//! Updating the program from the project's GitHub releases.
//!
//! Each release is a numbered build. Its `latest.txt` gives the number, then one line for each
//! platform: `<platform> <sha256> <file>`. Only programs built by the release workflow have a
//! number (`OTS_BUILD`), so a build of your own never replaces itself.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use sha2::{Digest, Sha256};

const RELEASES: &str = "https://github.com/ZackaryH8/OpenTrainSim/releases";
/// More than any build will be, so a wrong file cannot fill the memory.
const LIMIT: u64 = 256 << 20;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

/// The number of this build, if the release workflow made it.
pub fn build() -> Option<u32> {
    option_env!("OTS_BUILD")?.parse().ok()
}

/// The name this platform has in the manifest.
fn platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("windows-x64"),
        ("linux", "x86_64") => Some("linux-x64"),
        ("macos", "x86_64") => Some("macos-x64"),
        ("macos", "aarch64") => Some("macos-arm64"),
        _ => None,
    }
}

/// A newer build than this one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Release {
    build: u32,
    sha256: String,
    file: String,
}

/// The release the manifest offers this platform, if it is newer than build `have`.
fn newer(manifest: &str, have: u32, platform: &str) -> Option<Release> {
    let mut lines = manifest.lines();
    let build = lines.next()?.strip_prefix("build=")?.trim().parse().ok()?;
    if build <= have {
        return None;
    }
    lines.find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next()? == platform).then_some(())?;
        Some(Release {
            build,
            sha256: words.next()?.to_owned(),
            file: words.next()?.to_owned(),
        })
    })
}

fn get(url: &str) -> Result<Vec<u8>> {
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(600)));
    // The system's TLS and certificates.
    #[cfg(windows)]
    let config = config.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    let agent: ureq::Agent = config.build().into();
    let mut response = agent.get(url).call()?;
    Ok(response
        .body_mut()
        .with_config()
        .limit(LIMIT)
        .read_to_vec()?)
}

fn check(releases: &str, have: u32, platform: &str) -> Result<Option<Release>> {
    let manifest = get(&format!("{releases}/latest/download/latest.txt"))?;
    Ok(newer(&String::from_utf8(manifest)?, have, platform))
}

/// Puts the release's program where `program` is. The old one stays beside it until the next
/// start, as Windows cannot delete a program that is running.
fn install(releases: &str, release: &Release, program: &Path) -> Result<()> {
    let bytes = get(&format!(
        "{releases}/download/build-{}/{}",
        release.build, release.file
    ))?;
    let sum: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if !sum.eq_ignore_ascii_case(&release.sha256) {
        return Err("the download does not match its checksum".into());
    }
    let new = program.with_extension("new");
    let old = program.with_extension("old");
    fs::write(&new, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&new, fs::Permissions::from_mode(0o755))?;
    }
    fs::rename(program, &old)?;
    if let Err(error) = fs::rename(&new, program) {
        fs::rename(&old, program)?;
        return Err(error.into());
    }
    Ok(())
}

#[derive(Debug, Default)]
enum State {
    /// Nothing to show: not checked, checking, or up to date.
    #[default]
    Quiet,
    Available(Release),
    Downloading,
    /// Installed at this path; starting it finishes the update.
    Ready(PathBuf),
    Failed(Release),
}

/// Looks for a newer build and installs it, on other threads. Does nothing until [`start`].
///
/// [`start`]: Updater::start
#[derive(Debug, Default)]
pub struct Updater {
    state: State,
    news: Option<Receiver<State>>,
}

impl Updater {
    /// Clears away the last update's leftovers and asks whether there is a newer build. A check
    /// that fails (no network, say) is only printed.
    pub fn start(&mut self) {
        let (Some(have), Some(platform)) = (build(), platform()) else {
            return;
        };
        if let Ok(program) = std::env::current_exe() {
            let _ = fs::remove_file(program.with_extension("old"));
        }
        self.run(move || match check(RELEASES, have, platform) {
            Ok(Some(release)) => State::Available(release),
            Ok(None) => State::Quiet,
            Err(error) => {
                eprintln!("cannot check for updates: {error}");
                State::Quiet
            }
        });
    }

    fn run(&mut self, work: impl FnOnce() -> State + Send + 'static) {
        let (send, news) = mpsc::channel();
        self.news = Some(news);
        std::thread::spawn(move || send.send(work()));
    }

    /// Takes what the other thread found. True if there is something new to draw.
    pub fn poll(&mut self) -> bool {
        let Some(state) = self.news.as_ref().and_then(|news| news.try_recv().ok()) else {
            return false;
        };
        self.state = state;
        self.news = None;
        true
    }

    /// What the update button says, if there should be one.
    pub fn label(&self) -> Option<String> {
        match &self.state {
            State::Quiet => None,
            State::Available(release) => Some(format!("Update to build {}", release.build)),
            State::Downloading => Some("Downloading update...".into()),
            State::Ready(_) => Some("Restart to finish update".into()),
            State::Failed(_) => Some("Update failed, try again".into()),
        }
    }

    /// The button was pressed. Returns the program to start when it is time to restart.
    pub fn press(&mut self) -> Option<PathBuf> {
        match &self.state {
            State::Available(release) | State::Failed(release) => {
                let release = release.clone();
                self.state = State::Downloading;
                self.run(move || {
                    // Asked before the swap: afterwards Linux names the old file.
                    let done = std::env::current_exe()
                        .map_err(Into::into)
                        .and_then(|program| {
                            install(RELEASES, &release, &program).map(|()| program)
                        });
                    match done {
                        Ok(program) => State::Ready(program),
                        Err(error) => {
                            eprintln!("cannot update: {error}");
                            State::Failed(release)
                        }
                    }
                });
                None
            }
            State::Ready(program) => Some(program.clone()),
            State::Quiet | State::Downloading => None,
        }
    }
}

#[cfg(test)]
mod tests;
