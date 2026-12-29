//! Native Riot Games Client discovery, launching, and Vanguard-safe process tracking.
//!
//! Reads `C:\ProgramData\Riot Games\RiotClientInstalls.json` on Windows to
//! discover installed Riot titles (League of Legends, VALORANT, Teamfight
//! Tactics, Legends of Runeterra, 2XKO, etc.), launches each directly via
//! `RiotClientServices.exe --launch-product=<id> --launch-patchline=live`, and
//! tracks the real game process by both install folder and image basename
//! (`p.name()`) so Riot Vanguard's `OpenProcess` restrictions cannot break
//! session tracking.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use irori_core::process::{self, CommandSpec};
use irori_core::{GameInfo, GameWatch, InstallPlatform, InstalledInfo, Runner};

pub const ID: &str = "riot";
pub const DISPLAY_NAME: &str = "Riot Games";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RiotGame {
    pub product_id: String,
    pub launch_product: String,
    pub title: String,
    pub install_dir: PathBuf,
    pub client_exe: PathBuf,
    pub track_exes: Vec<String>,
    pub icon_path: Option<PathBuf>,
}

impl RiotGame {
    pub fn app_name(&self) -> String {
        format!("{ID}:{}", self.product_id)
    }

    pub fn launch_command(&self) -> CommandSpec {
        CommandSpec::new(self.client_exe.to_string_lossy().into_owned())
            .arg(format!("--launch-product={}", self.launch_product))
            .arg("--launch-patchline=live")
    }
}

struct KnownRiotTitle {
    product_id: &'static str,
    launch_product: &'static str,
    title: &'static str,
    track_exes: &'static [&'static str],
}

fn classify_install_dir(path: &Path) -> Option<KnownRiotTitle> {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    if lower.contains("valorant") {
        return Some(KnownRiotTitle {
            product_id: "valorant",
            launch_product: "valorant",
            title: "VALORANT",
            track_exes: &["VALORANT-Win64-Shipping.exe"],
        });
    }
    if lower.contains("teamfight tactics") || lower.contains("teamfighttactics") {
        return Some(KnownRiotTitle {
            product_id: "teamfighttactics",
            launch_product: "league_of_legends",
            title: "Teamfight Tactics",
            track_exes: &["LeagueClientUx.exe", "League of Legends.exe"],
        });
    }
    if lower.contains("league of legends") || lower.contains("league_of_legends") {
        return Some(KnownRiotTitle {
            product_id: "league_of_legends",
            launch_product: "league_of_legends",
            title: "League of Legends",
            track_exes: &["LeagueClientUx.exe", "League of Legends.exe"],
        });
    }
    if lower.contains("runeterra") || lower.contains("bacon") {
        return Some(KnownRiotTitle {
            product_id: "bacon",
            launch_product: "bacon",
            title: "Legends of Runeterra",
            track_exes: &["LoR.exe"],
        });
    }
    if lower.contains("2xko") || lower.contains("lion") {
        return Some(KnownRiotTitle {
            product_id: "lion",
            launch_product: "lion",
            title: "2XKO",
            track_exes: &["Lion-Win64-Shipping.exe"],
        });
    }
    None
}

fn find_metadata_icon(program_data: &Path, product_id: &str) -> Option<PathBuf> {
    let ico = program_data
        .join("Riot Games")
        .join("Metadata")
        .join(format!("{product_id}.live"))
        .join(format!("{product_id}.live.ico"));
    ico.is_file().then_some(ico)
}

/// Scan `C:\ProgramData\Riot Games\RiotClientInstalls.json` on Windows for
/// installed Riot Games titles.
pub fn scan_windows() -> Vec<RiotGame> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let program_data = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    let installs_path = program_data
        .join("Riot Games")
        .join("RiotClientInstalls.json");
    let Ok(raw) = std::fs::read_to_string(&installs_path) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let default_client = json
        .get("rc_live")
        .or_else(|| json.get("rc_default"))
        .and_then(serde_json::Value::as_str)
        .map(PathBuf::from);
    let Some(assoc) = json
        .get("associated_client")
        .and_then(serde_json::Value::as_object)
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (dir_str, client_val) in assoc {
        let install_dir = PathBuf::from(dir_str);
        if !install_dir.exists() {
            continue;
        }
        let client_exe = client_val
            .as_str()
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(|| default_client.clone().filter(|p| p.is_file()));
        let Some(client_exe) = client_exe else {
            continue;
        };

        let (product_id, launch_product, title, track_exes) =
            if let Some(known) = classify_install_dir(&install_dir) {
                (
                    known.product_id.to_owned(),
                    known.launch_product.to_owned(),
                    known.title.to_owned(),
                    known
                        .track_exes
                        .iter()
                        .map(|s| (*s).to_owned())
                        .collect::<Vec<_>>(),
                )
            } else {
                let folder = install_dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|n| !n.eq_ignore_ascii_case("live"))
                    .or_else(|| {
                        install_dir
                            .parent()
                            .and_then(|p| p.file_name())
                            .map(|n| n.to_string_lossy().into_owned())
                    })
                    .unwrap_or_else(|| "Riot Game".to_owned());
                let slug: String = folder
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() {
                            c.to_ascii_lowercase()
                        } else {
                            '_'
                        }
                    })
                    .collect();
                (slug.clone(), slug, folder, Vec::new())
            };

        if !seen.insert(product_id.clone()) {
            continue;
        }
        let icon_path = find_metadata_icon(&program_data, &product_id);
        out.push(RiotGame {
            product_id,
            launch_product,
            title,
            install_dir,
            client_exe,
            track_exes,
            icon_path,
        });
    }
    out
}

pub fn game_info(g: &RiotGame) -> GameInfo {
    GameInfo {
        runner: Some(Runner::Launchers),
        app_name: g.app_name(),
        title: g.title.clone(),
        developer: Some(DISPLAY_NAME.to_owned()),
        publisher: Some(DISPLAY_NAME.to_owned()),
        art_icon: g
            .icon_path
            .as_ref()
            .map(|p| format!("file://{}", p.display())),
        is_installed: true,
        install: Some(InstalledInfo {
            install_path: g.install_dir.display().to_string(),
            executable: g.client_exe.display().to_string(),
            platform: InstallPlatform::Windows,
            ..Default::default()
        }),
        installable: false,
        third_party_managed_app: Some(DISPLAY_NAME.to_owned()),
        platforms: vec![InstallPlatform::Windows],
        folder_name: g
            .install_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned()),
        ..Default::default()
    }
    .finalize()
}

/// Vanguard-safe process watcher for Riot Games: matches by install folder OR
/// process image name (`p.name()`), which Windows still exposes even when Riot
/// Vanguard blocks `OpenProcess` command-line / path inspection.
pub struct RiotWatch {
    folder: String,
    track_exes: Vec<String>,
    sys: parking_lot::Mutex<Option<sysinfo::System>>,
}

impl RiotWatch {
    pub fn new(folder: String, track_exes: Vec<String>) -> Self {
        Self {
            folder,
            track_exes,
            sys: parking_lot::Mutex::new(None),
        }
    }

    fn with_processes<R>(&self, f: impl FnOnce(&sysinfo::System) -> R) -> Option<R> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
        let mut guard = self.sys.lock();
        let sys = match guard.as_mut() {
            Some(sys) => sys,
            None => match System::new() {
                Ok(sys) => guard.insert(sys),
                Err(e) => {
                    tracing::warn!("listing riot processes: {e}");
                    return None;
                }
            },
        };
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cmd(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
        Some(f(sys))
    }

    fn matches_process(&self, p: &sysinfo::Process) -> bool {
        if let Some(name) = p.name().to_str()
            && self
                .track_exes
                .iter()
                .any(|want| name.eq_ignore_ascii_case(want))
        {
            return true;
        }
        let cmd: Vec<String> = p
            .cmd()
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let exe = process::resolve_process_exe(p.pid().as_u32(), p.exe());
        process::runs_from(&self.folder, exe.as_deref(), &cmd)
    }
}

impl GameWatch for RiotWatch {
    fn running(&self) -> bool {
        self.with_processes(|sys| sys.processes().values().any(|p| self.matches_process(p)))
            .unwrap_or(false)
    }

    fn stop(&self, force: bool) {
        self.with_processes(|sys| {
            for p in sys.processes().values() {
                if self.matches_process(p) {
                    if force {
                        p.kill();
                    } else if p.kill_with(sysinfo::Signal::Term).is_none() {
                        tracing::debug!(
                            pid = p.pid().as_u32(),
                            "graceful stop unavailable for riot process"
                        );
                    }
                }
            }
        });
    }
}
