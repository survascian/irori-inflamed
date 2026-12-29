//! Big Picture look state: active theme, layout, cover shape, pack overrides,
//! and resolved colors.

use irori_core::UiPrefs;
use irori_core::big_picture_prefs::BigPicturePrefs;
use irori_core::settings::AnimatedArtworkMode;

use crate::backdrop_style::BackdropBlur;
use crate::colors::Colors;
use crate::editor_draft::{Editor, EditorSnapshot, apply_appearance_overrides};
use crate::layout::HomeLayout;
use crate::pack_runtime::ActiveBpPack;
use crate::shelves::BpShelfSlot;
use crate::theme::store::{ThemeRef, UserTheme};
use crate::theme::{
    BpUserOverrides, CoverShape, CoverStyle, ResolvedFocusStyle, Rgb, ShelfKind, Theme, gallery,
};

/// The theme and layout in use, the user's own themes, and the editor.
pub struct Look {
    pub layout: HomeLayout,
    pub layout_explicit: bool,
    pub active: ThemeRef,
    pub accent: Option<Rgb>,
    pub backdrop: Option<String>,
    pub shelves: Option<Vec<ShelfKind>>,
    pub raw_shelves: Option<Vec<String>>,
    pub cover_shape: Option<CoverShape>,
    pub auto_accent: bool,
    pub expand_focused_cover: bool,
    pub custom_sound_pack: Option<String>,
    pub backdrop_blur: BackdropBlur,
    pub backdrop_opacity: Option<u8>,
    pub animated_artwork: AnimatedArtworkMode,
    pub theme: Theme,
    pub pack: Option<ActiveBpPack>,
    pub user: Vec<UserTheme>,
    pub loaded: bool,
    pub editor: Option<Editor>,
    pub visual_picker_snapshot: Option<(EditorSnapshot, usize)>,
}

fn parse_backdrop_setting(raw: &str) -> Option<String> {
    match raw.trim() {
        "art" | "gradient" | "solid" => Some(raw.trim().to_owned()),
        _ => None,
    }
}

fn parse_shelves_setting(raw: Option<&[String]>) -> Option<Vec<ShelfKind>> {
    let ids = raw?;
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(kind) = ShelfKind::from_id(id)
            && !out.contains(&kind)
        {
            out.push(kind);
        }
    }
    Some(out)
}

impl Look {
    pub fn from_app(app: &irori_core::AppSettings) -> Self {
        let mut look = Self::new(&app.ui);
        look.follow_big_picture_prefs(&app.big_picture);
        look
    }

    pub fn new(ui: &UiPrefs) -> Self {
        let mut look = Self {
            layout: HomeLayout::default(),
            layout_explicit: false,
            active: ThemeRef::BuiltIn(gallery::DEFAULT_ID.into()),
            accent: None,
            backdrop: None,
            shelves: None,
            raw_shelves: None,
            cover_shape: None,
            auto_accent: false,
            expand_focused_cover: false,
            custom_sound_pack: None,
            backdrop_blur: BackdropBlur::Auto,
            backdrop_opacity: None,
            animated_artwork: AnimatedArtworkMode::Off,
            theme: Theme::default(),
            pack: None,
            user: Vec::new(),
            loaded: false,
            editor: None,
            visual_picker_snapshot: None,
        };
        look.follow_settings(ui);
        look
    }

    pub fn theme(&self) -> &Theme {
        self.editor.as_ref().map_or(&self.theme, |e| &e.draft)
    }

    pub fn layout(&self) -> HomeLayout {
        match &self.editor {
            Some(editor) => editor.layout,
            None if !self.layout_explicit => self
                .pack
                .as_ref()
                .map_or(self.layout, |p| p.resolved.layout),
            None => self.layout,
        }
    }

    pub fn effective_cover_style(&self) -> CoverStyle {
        if let Some(editor) = &self.editor {
            return editor.draft.covers;
        }
        self.pack
            .as_ref()
            .map_or(self.theme.covers, |p| p.resolved.covers.cover_style())
    }

    pub fn effective_focus_style(&self) -> ResolvedFocusStyle {
        self.pack
            .as_ref()
            .map_or_else(ResolvedFocusStyle::default, |p| p.resolved.focus)
    }

    pub fn effective_pack_shelves(&self) -> Option<&[BpShelfSlot]> {
        self.pack.as_ref().map(|p| p.resolved.shelves.as_slice())
    }

    pub fn follow_settings(&mut self, ui: &UiPrefs) -> bool {
        let layout_explicit = !ui.big_picture_layout.trim().is_empty();
        let layout = HomeLayout::from_setting(&ui.big_picture_layout);
        let active = ThemeRef::parse(&ui.big_picture_theme);
        let accent = Rgb::parse(&ui.big_picture_accent);
        let backdrop = parse_backdrop_setting(&ui.big_picture_backdrop);
        let shelves = parse_shelves_setting(ui.big_picture_shelves.as_deref());
        let raw_shelves = ui.big_picture_shelves.clone();
        let animated = ui.animated_artwork;
        if layout == self.layout
            && layout_explicit == self.layout_explicit
            && active == self.active
            && accent == self.accent
            && backdrop == self.backdrop
            && shelves == self.shelves
            && raw_shelves == self.raw_shelves
            && animated == self.animated_artwork
        {
            return false;
        }
        self.layout = layout;
        self.layout_explicit = layout_explicit;
        self.active = active;
        self.accent = accent;
        self.backdrop = backdrop;
        self.shelves = shelves;
        self.raw_shelves = raw_shelves;
        self.animated_artwork = animated;
        self.resolve();
        true
    }

    pub fn follow_app(&mut self, app: &irori_core::AppSettings) -> bool {
        let a = self.follow_settings(&app.ui);
        let b = self.follow_big_picture_prefs(&app.big_picture);
        a || b
    }

    pub fn auto_accent(&self) -> bool {
        self.editor
            .as_ref()
            .map_or(self.auto_accent, |e| e.auto_accent)
    }

    pub fn expand_focused_cover(&self) -> bool {
        match &self.editor {
            Some(editor) => editor.expand_focused_cover,
            None => {
                self.expand_focused_cover
                    || self
                        .pack
                        .as_ref()
                        .is_some_and(|p| p.resolved.covers.expand_focused_cover)
            }
        }
    }

    pub fn backdrop_blur(&self) -> BackdropBlur {
        match &self.editor {
            Some(editor) => editor.backdrop_blur,
            None if self.backdrop_blur != BackdropBlur::Auto => self.backdrop_blur,
            None => self
                .pack
                .as_ref()
                .map_or(self.backdrop_blur, |p| p.resolved.backdrop_blur),
        }
    }

    pub fn backdrop_opacity(&self) -> Option<u8> {
        match &self.editor {
            Some(editor) => editor.backdrop_opacity,
            None if self.backdrop_opacity.is_some() => self.backdrop_opacity,
            None => self.pack.as_ref().and_then(|p| p.resolved.backdrop_opacity),
        }
    }

    pub fn pack_overrides(&self) -> BpUserOverrides {
        BpUserOverrides {
            layout: self.layout_explicit.then_some(self.layout),
            accent: self.accent,
            cover_shape: self.cover_shape,
            expand_focused_cover: self.expand_focused_cover.then_some(true),
            auto_accent: None,
            launch_splash: None,
            startup_intro: None,
            shelves: self
                .raw_shelves
                .as_deref()
                .map(|raw| BpShelfSlot::parse_list(raw.iter().map(String::as_str))),
            backdrop_blur: (self.backdrop_blur != BackdropBlur::Auto).then_some(self.backdrop_blur),
            backdrop_opacity: self.backdrop_opacity,
        }
    }

    pub fn follow_big_picture_prefs(&mut self, bp: &BigPicturePrefs) -> bool {
        let shape = bp.cover_shape.as_deref().and_then(CoverShape::from_id);
        let sound_pack = bp
            .custom_sound_pack
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let blur = BackdropBlur::from_pref(bp.backdrop_blur.as_deref());
        let opacity = bp.backdrop_opacity.map(|p| p.min(100));
        if shape == self.cover_shape
            && bp.auto_accent == self.auto_accent
            && bp.expand_focused_cover == self.expand_focused_cover
            && sound_pack == self.custom_sound_pack
            && blur == self.backdrop_blur
            && opacity == self.backdrop_opacity
        {
            return false;
        }
        self.cover_shape = shape;
        self.auto_accent = bp.auto_accent;
        self.expand_focused_cover = bp.expand_focused_cover;
        self.custom_sound_pack = sound_pack;
        self.backdrop_blur = blur;
        self.backdrop_opacity = opacity;
        self.resolve();
        true
    }

    pub fn resolved_colors(
        &self,
        focused: Option<&irori_core::GameInfo>,
        cx: &mut gpui_kit::App,
    ) -> Colors {
        if self.editor.is_none()
            && let Some(pack) = self.pack.as_ref()
            && let Some(colors) = pack.resolve_colors(&self.pack_overrides(), focused, cx)
        {
            return colors;
        }
        let mut c = Colors::of(cx, self.theme());
        if self.auto_accent()
            && let Some(url) = focused
                .and_then(|g| g.hero_art().or_else(|| g.cover_art()))
                .map(str::to_owned)
            && let Some(amb) = irori_ui::art::ambient(&url, cx)
        {
            c = c.with_auto_accent(irori_ui::style::art_tint(amb.rgb, cx));
        }
        c
    }

    pub fn resolve(&mut self) {
        let base = self
            .find(&self.active)
            .unwrap_or_else(|| gallery::all()[0].theme.clone());
        let mut theme = apply_appearance_overrides(
            base,
            self.accent,
            self.backdrop.as_deref(),
            self.shelves.as_deref(),
        );
        if let Some(shape) = self.cover_shape {
            theme.covers.shape = shape;
        }
        self.theme = theme;
    }

    pub fn find(&self, r: &ThemeRef) -> Option<Theme> {
        match r {
            ThemeRef::BuiltIn(id) => gallery::get(id).map(|b| b.theme.clone()),
            ThemeRef::User(id) => self
                .user
                .iter()
                .find(|u| &u.id == id)
                .map(|u| u.theme.clone()),
        }
    }

    pub fn choices(&self) -> Vec<ThemeRef> {
        gallery::all()
            .iter()
            .map(|b| ThemeRef::BuiltIn(b.id.into()))
            .chain(self.user.iter().map(|u| ThemeRef::User(u.id.clone())))
            .collect()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct InfoStyle {
    pub title: f32,
    pub logo: f32,
    pub lines: usize,
    pub centered: bool,
    pub max_w: f32,
}

const DEFAULT_LOGO_BOOST_PCT: u32 = 100;
const MIN_LOGO_BOOST_PCT: u32 = 60;
const MAX_LOGO_BOOST_PCT: u32 = 200;
const LOGO_BOOST_STEP: i32 = 10;

/// Stored percentage (`60..=200`) scaling smart clearlogos; `0` = uninitialized.
static LOGO_BOOST_PCT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn logo_boost_file() -> std::path::PathBuf {
    irori_core::Paths::get()
        .config
        .join("bigpicture")
        .join("logo-boost.txt")
}

/// Current user-configured Big Picture clearlogo scale percentage (`60..=200`).
pub fn logo_boost_pct() -> u32 {
    use std::sync::atomic::Ordering;
    let cached = LOGO_BOOST_PCT.load(Ordering::Relaxed);
    if cached != 0 {
        return cached;
    }
    let loaded = std::fs::read_to_string(logo_boost_file())
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .map(|v| v.clamp(MIN_LOGO_BOOST_PCT, MAX_LOGO_BOOST_PCT))
        .unwrap_or(DEFAULT_LOGO_BOOST_PCT);
    LOGO_BOOST_PCT.store(loaded, Ordering::Relaxed);
    loaded
}

/// Step the clearlogo scale percentage by `delta * 10%` and persist it.
pub fn step_logo_boost(delta: i32, wrap: bool) -> u32 {
    use std::sync::atomic::Ordering;
    let cur = logo_boost_pct() as i32;
    let raw = cur + delta * LOGO_BOOST_STEP;
    let next = if wrap {
        if raw > MAX_LOGO_BOOST_PCT as i32 {
            MIN_LOGO_BOOST_PCT
        } else if raw < MIN_LOGO_BOOST_PCT as i32 {
            MAX_LOGO_BOOST_PCT
        } else {
            raw as u32
        }
    } else {
        raw.clamp(MIN_LOGO_BOOST_PCT as i32, MAX_LOGO_BOOST_PCT as i32) as u32
    };
    LOGO_BOOST_PCT.store(next, Ordering::Relaxed);
    let path = logo_boost_file();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, next.to_string());
    next
}

/// Smart aspect-balanced clearlogo sizing: boosts square/vertical logos so they
/// match the visual presence of wide horizontal logos, then applies the user's
/// `Logo scale` percentage (`60%..=200%`). `aspect` is `height / width`.
pub fn logo_box_size(base_h: f32, max_w: f32, aspect: Option<f32>) -> (f32, f32) {
    const REF_ASPECT_WH: f32 = 2.4;
    const MAX_ASPECT_BOOST: f32 = 2.2;
    let user_scale = logo_boost_pct() as f32 / 100.0;
    let w = max_w.min(base_h * 3.8 * user_scale.max(1.0));
    let h = match aspect.filter(|a| a.is_finite() && *a > 0.05 && *a < 10.0) {
        Some(hw) => {
            let aspect_wh = 1.0 / hw;
            let boost = (REF_ASPECT_WH / aspect_wh)
                .powf(0.65)
                .clamp(1.0, MAX_ASPECT_BOOST);
            (base_h * boost * user_scale).min(w * hw)
        }
        None => base_h * user_scale,
    };
    (h.clamp(base_h * 0.5, base_h * 2.8), w)
}

fn spotlight_source_file() -> std::path::PathBuf {
    irori_core::Paths::get()
        .config
        .join("bigpicture")
        .join("spotlight-source.txt")
}

static SPOTLIGHT_SOURCE_CACHE: std::sync::OnceLock<parking_lot::Mutex<Option<String>>> =
    std::sync::OnceLock::new();

/// Current Spotlight landing pool key: `"all"`, `"installed"`, or `"collection:<name>"`.
pub fn spotlight_source_key() -> String {
    let cell = SPOTLIGHT_SOURCE_CACHE.get_or_init(|| parking_lot::Mutex::new(None));
    let mut guard = cell.lock();
    if let Some(ref cached) = *guard {
        return cached.clone();
    }
    let loaded = std::fs::read_to_string(spotlight_source_file())
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "all".into());
    *guard = Some(loaded.clone());
    loaded
}

fn set_spotlight_source_key(key: String) {
    let cell = SPOTLIGHT_SOURCE_CACHE.get_or_init(|| parking_lot::Mutex::new(None));
    *cell.lock() = Some(key.clone());
    let path = spotlight_source_file();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, key);
}

fn spotlight_source_options(cx: &gpui_kit::App) -> Vec<(String, String)> {
    let mut opts = vec![
        ("all".to_owned(), "All games".to_owned()),
        ("installed".to_owned(), "Installed".to_owned()),
    ];
    let user = &irori_ui::models(cx).library.read(cx).user;
    for name in user.categories.keys() {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            opts.push((format!("collection:{name}"), trimmed.to_owned()));
        }
    }
    opts
}

/// Human-readable label for the currently selected Spotlight landing pool.
pub fn spotlight_source_label(cx: &gpui_kit::App) -> gpui_kit::SharedString {
    let key = spotlight_source_key();
    let opts = spotlight_source_options(cx);
    opts.into_iter()
        .find(|(k, _)| *k == key)
        .map(|(_, label)| label)
        .unwrap_or_else(|| "All games".to_owned())
        .into()
}

/// Cycle the Spotlight landing pool (`All games` / `Installed` / user collections).
pub fn step_spotlight_source(delta: i32, wrap: bool, cx: &gpui_kit::App) -> String {
    let opts = spotlight_source_options(cx);
    if opts.is_empty() {
        return "all".into();
    }
    let cur_key = spotlight_source_key();
    let cur_ix = opts.iter().position(|(k, _)| *k == cur_key).unwrap_or(0) as i32;
    let len = opts.len() as i32;
    let next_ix = if wrap {
        (cur_ix + delta).rem_euclid(len) as usize
    } else {
        (cur_ix + delta).clamp(0, len - 1) as usize
    };
    let next_key = opts[next_ix].0.clone();
    set_spotlight_source_key(next_key.clone());
    next_key
}
