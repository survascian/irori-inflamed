//! The marks of the stores, launchers and emulators Irori names, from the project’s brand assets
//! (`assets/brand/stores`, see its `NOTICE.md`). Each is drawn
//! whole, in one colour: the text colour where it stands, so it reads on
//! every theme the way an icon does. A brand without a mark there is named
//! in text instead.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use irori_core::{Paths, Runner};

const STORE_LOGOS_ZST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/assets/store_logos.zst"));

static STORE_SVGS: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
static CUSTOM_SVGS: OnceLock<Mutex<HashMap<String, Option<&'static [u8]>>>> = OnceLock::new();

/// Built-in monochrome Xbox sphere mark (`24×24`, inherits `currentColor`).
pub const XBOX_SVG: &[u8] = br#"<svg role="img" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M12 0C5.373 0 0 5.373 0 12c0 6.627 5.373 12 12 12 6.627 0 12-5.373 12-12 0-6.627-5.373-12-12-12zm4.826 3.553c.79.39 1.52.893 2.164 1.49-2.203-1.087-4.74-.144-6.99 1.38-2.25-1.524-4.787-2.467-6.99-1.38.644-.597 1.374-1.1 2.164-1.49C9.04 2.66 10.75 2.52 12 3.31c1.25-.79 2.96-.65 4.826.243zm-12.11 2.64c1.737.09 3.635 1.157 5.475 2.93C7.224 12.19 5.016 15.86 4.74 18.67A10.17 10.17 0 0 1 1.8 12c0-2.16.675-4.162 1.825-5.807.35-.02.718-.018 1.09 0zm14.568 0c.372-.018.74-.02 1.09 0A10.17 10.17 0 0 1 22.2 12c0 2.567-.95 4.91-2.517 6.7-.276-2.81-2.484-6.48-5.45-9.577 1.84-1.773 3.738-2.84 5.45-2.93zM12 11.12c3.275 3.163 5.71 7.015 5.955 9.615A10.14 10.14 0 0 1 12 22.2a10.14 10.14 0 0 1-5.955-1.465C6.29 18.135 8.725 14.283 12 11.12z"/></svg>"#;

/// Built-in monochrome Riot Games fist mark (`24×24`, inherits `currentColor`).
pub const RIOT_SVG: &[u8] = br#"<svg role="img" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><path d="M13.458.86 0 7.093l3.353 12.761 2.552-.313-.701-8.024.838-.373 1.447 8.202 4.361-.535-.775-8.857.83-.37 1.591 9.025 4.412-.542-.849-9.708.84-.374 1.74 9.87L24 16.318V3.5L13.458.86zm.316 19.356.222 1.256L24 23.14v-4.18l-10.22 1.256z"/></svg>"#;

/// Load a user-imported custom SVG icon from `<config>/store-icons/<slug>.svg`,
/// cached once per slug per session.
pub fn custom_store_svg(slug: &str) -> Option<&'static [u8]> {
    let key = slug.trim().to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    let cache = CUSTOM_SVGS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(cached) = guard.get(&key)
    {
        return *cached;
    }
    let path = Paths::get()
        .config
        .join("store-icons")
        .join(format!("{key}.svg"));
    let loaded = std::fs::read(&path)
        .ok()
        .filter(|bytes| !bytes.is_empty())
        .map(|bytes| -> &'static [u8] { Box::leak(bytes.into_boxed_slice()) });
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, loaded);
    }
    loaded
}

/// Custom user SVG override for `runner`, checking `<config>/store-icons/`.
pub fn custom_runner_svg(runner: &Runner) -> Option<&'static [u8]> {
    match runner {
        Runner::Sideload => custom_store_svg("other").or_else(|| custom_store_svg("sideload")),
        Runner::Recomp => custom_store_svg("recomp"),
        Runner::Xbox => custom_store_svg("xbox"),
        Runner::Steam => custom_store_svg("steam"),
        Runner::Legendary => custom_store_svg("epicgames").or_else(|| custom_store_svg("epic")),
        Runner::Gog => custom_store_svg("gog"),
        Runner::Itch => custom_store_svg("itch"),
        Runner::GameJolt => custom_store_svg("gamejolt"),
        Runner::Psn => custom_store_svg("playstation").or_else(|| custom_store_svg("psn")),
        Runner::Nile => custom_store_svg("amazon").or_else(|| custom_store_svg("nile")),
        Runner::Zoom => custom_store_svg("zoom"),
        Runner::Emulation => custom_store_svg("emulation"),
        Runner::Launchers => custom_store_svg("launchers"),
        Runner::BattleNet => custom_store_svg("battlenet"),
        Runner::Extension(id) => custom_store_svg(id),
    }
}

/// A brand Irori has a mark for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StoreLogo {
    Steam,
    EpicGames,
    Gog,
    Itch,
    GameJolt,
    PlayStation,
    BattleNet,
    Ea,
    Ubisoft,
    Rockstar,
    RetroArch,
    Dolphin,
    Lutris,
    Heroic,
    Bottles,
    Faugus,
    Playnite,
    Romm,
    Thunderstore,
    GameBanana,
    NexusMods,
    Scummvm,
    Nuuvem,
    GamersGate,
    GreenManGaming,
    Fanatical,
    HumbleBundle,
    IndieGala,
    TapTap,
}

impl StoreLogo {
    /// Every mark, for tests.
    pub const ALL: [StoreLogo; 29] = [
        StoreLogo::Steam,
        StoreLogo::EpicGames,
        StoreLogo::Gog,
        StoreLogo::Itch,
        StoreLogo::GameJolt,
        StoreLogo::PlayStation,
        StoreLogo::BattleNet,
        StoreLogo::Ea,
        StoreLogo::Ubisoft,
        StoreLogo::Rockstar,
        StoreLogo::RetroArch,
        StoreLogo::Dolphin,
        StoreLogo::Lutris,
        StoreLogo::Heroic,
        StoreLogo::Bottles,
        StoreLogo::Faugus,
        StoreLogo::Playnite,
        StoreLogo::Romm,
        StoreLogo::Thunderstore,
        StoreLogo::GameBanana,
        StoreLogo::NexusMods,
        StoreLogo::Scummvm,
        StoreLogo::Nuuvem,
        StoreLogo::GamersGate,
        StoreLogo::GreenManGaming,
        StoreLogo::Fanatical,
        StoreLogo::HumbleBundle,
        StoreLogo::IndieGala,
        StoreLogo::TapTap,
    ];

    /// A store's mark. Amazon, ZOOM and Xbox have none in Simple Icons,
    /// and added games, ROMs and launchers aren't one brand.
    pub fn of_runner(runner: &Runner) -> Option<Self> {
        Some(match runner {
            Runner::Steam => StoreLogo::Steam,
            Runner::Legendary => StoreLogo::EpicGames,
            Runner::Gog => StoreLogo::Gog,
            Runner::Itch => StoreLogo::Itch,
            Runner::GameJolt => StoreLogo::GameJolt,
            Runner::Psn => StoreLogo::PlayStation,
            Runner::BattleNet => StoreLogo::BattleNet,
            Runner::Nile
            | Runner::Zoom
            | Runner::Xbox
            | Runner::Sideload
            | Runner::Emulation
            | Runner::Launchers
            | Runner::Recomp
            | Runner::Extension(_) => return None,
        })
    }

    /// A third-party launcher's mark by its id (`irori_launchers_data::Launcher::id`).
    pub fn of_launcher(id: &str) -> Option<Self> {
        Some(match id {
            "battlenet" => StoreLogo::BattleNet,
            "ea" => StoreLogo::Ea,
            "ubisoft" => StoreLogo::Ubisoft,
            "rockstar" => StoreLogo::Rockstar,
            "taptap" => StoreLogo::TapTap,
            _ => return None,
        })
    }

    /// An external desktop launcher's mark by its id (`heroic`, `lutris`,
    /// `bottles`, `faugus`, `playnite`, `scummvm`).
    pub fn of_importer(id: &str) -> Option<Self> {
        Some(match id {
            "heroic" => StoreLogo::Heroic,
            "lutris" => StoreLogo::Lutris,
            "bottles" => StoreLogo::Bottles,
            "faugus" => StoreLogo::Faugus,
            "playnite" => StoreLogo::Playnite,
            "scummvm" => StoreLogo::Scummvm,
            _ => return None,
        })
    }

    /// An emulator's mark by its engine id (`assets/engines/<id>.json`).
    pub fn of_engine(id: &str) -> Option<Self> {
        Some(match id {
            "retroarch" => StoreLogo::RetroArch,
            "dolphin" => StoreLogo::Dolphin,
            "scummvm" => StoreLogo::Scummvm,
            _ => return None,
        })
    }

    /// Index matching `STORE_LOGO_FILES` in `crates/ui/build.rs`.
    fn index(self) -> usize {
        match self {
            StoreLogo::Steam => 0,
            StoreLogo::EpicGames => 1,
            StoreLogo::Gog => 2,
            StoreLogo::Itch => 3,
            StoreLogo::GameJolt => 4,
            StoreLogo::PlayStation => 5,
            StoreLogo::BattleNet => 6,
            StoreLogo::Ea => 7,
            StoreLogo::Ubisoft => 8,
            StoreLogo::Rockstar => 9,
            StoreLogo::RetroArch => 10,
            StoreLogo::Dolphin => 11,
            StoreLogo::Lutris => 12,
            StoreLogo::Heroic => 13,
            StoreLogo::Bottles => 14,
            StoreLogo::Faugus => 15,
            StoreLogo::Playnite => 16,
            StoreLogo::Romm => 17,
            StoreLogo::Thunderstore => 18,
            StoreLogo::GameBanana => 19,
            StoreLogo::NexusMods => 20,
            StoreLogo::Scummvm => 21,
            StoreLogo::Nuuvem => 22,
            StoreLogo::GamersGate => 23,
            StoreLogo::GreenManGaming => 24,
            StoreLogo::Fanatical => 25,
            StoreLogo::HumbleBundle => 26,
            StoreLogo::IndieGala => 27,
            StoreLogo::TapTap => 28,
        }
    }

    /// Canonical pack-override slug (`icons/stores/<id>.svg`).
    pub fn asset_id(self) -> &'static str {
        const IDS: [&str; 29] = [
            "steam",
            "epicgames",
            "gog",
            "itch",
            "gamejolt",
            "playstation",
            "battlenet",
            "ea",
            "ubisoft",
            "rockstar",
            "retroarch",
            "dolphin",
            "lutris",
            "heroic",
            "bottles",
            "faugus",
            "playnite",
            "romm",
            "thunderstore",
            "gamebanana",
            "nexusmods",
            "scummvm",
            "nuuvem",
            "gamersgate",
            "greenmangaming",
            "fanatical",
            "humblebundle",
            "indiegala",
            "taptap",
        ];
        IDS.get(self.index()).copied().unwrap_or("steam")
    }

    /// Look up a `StoreLogo` by pack asset stem (accepting common store aliases).
    pub fn from_asset_id(id: &str) -> Option<Self> {
        let canonical = match id {
            "epic" | "legendary" => "epicgames",
            "gogdotcom" => "gog",
            "itchdotio" => "itch",
            "psn" => "playstation",
            "battledotnet" => "battlenet",
            "rockstargames" => "rockstar",
            "heroicgameslauncher" => "heroic",
            "nexus" => "nexusmods",
            other => other,
        };
        Self::ALL.into_iter().find(|l| l.asset_id() == canonical)
    }

    /// The bundled monochrome SVG.
    pub fn svg(self) -> &'static [u8] {
        let svgs = STORE_SVGS
            .get_or_init(|| crate::theme::unpack_zstd_bundle(STORE_LOGOS_ZST).unwrap_or_default());
        svgs.get(self.index()).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The mark as an icon: sized like one and drawn in the text colour
    /// (or whatever `text_color` the caller sets).
    pub fn icon(self) -> Icon {
        Icon::empty().path(format!("icons/stores/{}.svg", self.asset_id()))
    }
}

/// Full bare icon for a store or launcher mark over cover art (including
/// user-imported SVGs from `<config>/store-icons/`, Xbox, Other, and Recomp).
pub fn runner_cover_icon(runner: &Runner) -> Option<Icon> {
    if let Some(svg) = custom_runner_svg(runner) {
        return Some(Icon::empty().data(svg));
    }
    if let Some(logo) = StoreLogo::of_runner(runner) {
        return Some(logo.icon());
    }
    match runner {
        Runner::Xbox => Some(Icon::empty().data(XBOX_SVG)),
        Runner::Sideload => Some(Icon::new(IconName::Gamepad2)),
        Runner::Recomp => Some(Icon::new(IconName::Wrench)),
        _ => None,
    }
}

/// Full bare icon for a third-party launcher id over cover art.
pub fn launcher_cover_icon(id: &str) -> Option<Icon> {
    if let Some(svg) = custom_store_svg(id) {
        return Some(Icon::empty().data(svg));
    }
    if let Some(logo) = StoreLogo::of_launcher(id) {
        return Some(logo.icon());
    }
    if id.eq_ignore_ascii_case("xbox") {
        return Some(Icon::empty().data(XBOX_SVG));
    }
    if id.eq_ignore_ascii_case("riot") {
        return Some(Icon::empty().data(RIOT_SVG));
    }
    None
}

/// `runner`'s mark as an icon, else `fallback`: what store cards and
/// buttons show beside a store's name.
pub fn runner_icon(runner: &Runner, fallback: impl Into<Icon>) -> Icon {
    runner_cover_icon(runner).unwrap_or_else(|| fallback.into())
}

#[cfg(test)]
#[path = "store_logo_tests.rs"]
mod tests;
