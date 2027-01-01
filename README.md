> [!NOTE]
> **About this fork (`survascian/irori-inflamed`)**
>
> This fork contains **three separate branches** based on upstream [`v1.7.1`](https://github.com/irori-app/irori/releases/tag/v1.7.1) so each major feature can be reviewed cleanly on its own while also making my full modded `v1.7.1` build available for reference. *(None of these branches touch `main` or include unrelated/unreleased experiments.)*
>
> | Branch | Summary | Links |
> | --- | --- | --- |
> | **`feat/backloggd`** | **Backloggd integration only** (9 commits, 19 files, compiles standalone on `v1.7.1`) | [Browse branch](https://github.com/survascian/irori-inflamed/tree/feat/backloggd) · [Diff vs `v1.7.1`](https://github.com/irori-app/irori/compare/v1.7.1...survascian:irori-inflamed:feat/backloggd) |
> | **`feat/achievements`** | **Achievements Hub & Vault only** (2 commits, 19 files, compiles standalone on `v1.7.1`) | [Browse branch](https://github.com/survascian/irori-inflamed/tree/feat/achievements) · [Diff vs `v1.7.1`](https://github.com/irori-app/irori/compare/v1.7.1...survascian:irori-inflamed:feat/achievements) |
> | **`v1.7.1-mods`** | **Full personal modded `v1.7.1`** (41 commits = `feat/backloggd` + `feat/achievements` + Big Picture, Smooth Scroll, Riot, Playtime, Art & UI mods) | [Browse branch](https://github.com/survascian/irori-inflamed/tree/v1.7.1-mods) · [Diff vs `v1.7.1`](https://github.com/irori-app/irori/compare/v1.7.1...survascian:irori-inflamed:v1.7.1-mods) |

### Branch 1: `feat/backloggd` (Backloggd Integration Only)

Cleanly isolated on top of `v1.7.1` (9 commits, 19 files, `+5,715 / -35`, verified with `cargo check -p irori`):

* **WebView Sign-In & Session Sync** (`crates/sign-in/src/backloggd.rs`, `crates/sign-in/src/lib.rs`)
  * *Why:* Backloggd has no public OAuth/API key flow, so authenticating via an embedded WebView and syncing session cookies lets Irori read and write user logs natively without asking for raw credentials or manual cookie pasting.
  * *What:* Native Backloggd login flow and persistent session cookie sync.
* **Backloggd Service & Data Layer** (`crates/services/src/backloggd.rs`, `crates/services/src/lib.rs`)
  * *Why:* Keeps all Backloggd HTTP/HTML parsing, game matching, playthrough history, and rating lookups isolated in the service layer; also adds `appreviewhistogram` + `storesearch` fallback because Steam's standard store endpoint frequently omits or rate-limits review percentages for non-Steam / renamed entries.
  * *What:* Game matching, review/log submission, playthrough history fetching, Backloggd average rating lookup, and Steam user review % fetching.
* **Native GPUI Review & Playthrough Modal** (`crates/ui/src/backloggd.rs`, `crates/feature-game/src/page/menu/helpers.rs`, `crates/feature-library/src/view/menus.rs`)
  * *Why:* Opening a browser tab every time you finish or log a game breaks launcher flow, and Backloggd's web form makes it easy to accidentally create duplicate playthroughs instead of editing an existing one.
  * *What:* Native GPUI modal from game & library context menus, a unified calendar showing start/finish/playthrough range together, and a prompt to view/edit existing playthroughs or create a new log.
* **Native GPUI Backloggd Sidebar Hub** (`crates/ui/src/backloggd_page.rs`, `crates/irori/src/pages.rs`, `crates/irori/src/shell/render.rs`, `crates/irori/src/sidebar.rs`, `crates/ui/src/nav.rs`)
  * *Why:* Gives players a fast in-app place to browse their Backloggd profile/shelves alongside their Irori library, with a persistent WebView escape hatch for anything the native UI doesn't cover. Replaced the generic `Star` icon with a custom Backloggd `B` + underline SVG and `NotebookPen` so it isn't confused with Irori's Favorites/Stars.
  * *What:* Dedicated sidebar hub page, persistent WebView launcher, and custom Backloggd iconography.
* **Game Page Rating Pills (Backloggd + Steam)** (`crates/feature-game/src/compat_source.rs`, `crates/feature-game/src/hooks.rs`, `crates/feature-game/src/page/compat.rs`, `crates/feature-game/src/page/details.rs`, `crates/feature-game/src/page/details/helpers.rs`, `crates/feature-game/src/page/reception.rs`)
  * *Why:* Critic scores alone don't reflect community reception—especially for older, emulated, or non-Steam games—so surfacing Backloggd average and Steam user review % directly in the **About** card and **Details** panel gives immediate player-sentiment context.
  * *What:* Backloggd average rating and Steam user review % pills in both views.

### Branch 2: `feat/achievements` (Achievements Hub & Vault Only)

Cleanly isolated on top of `v1.7.1` (2 commits, 19 files, verified with `cargo check -p irori` with zero warnings):

* **Full-Library Achievements Hub & Trophy Cabinet** (`crates/feature-stats/src/achievements_hub/mod.rs`, `render_hero.rs`, `render_sections.rs`, `crates/ui/src/nav.rs`, `crates/irori/src/pages.rs`, `crates/irori/src/shell/render.rs`, `crates/irori/src/sidebar.rs`)
  * *Why:* Achievements were previously siloed inside individual game pages with no cross-library overview or trophy cabinet, clicking a game from an achievement summary landed on the game's default tab instead of its Achievements tab, and per-frame disk `is_file()` checks + date parsing + double `ScrollHandle` wrapping made scrolling jittery.
  * *What:* Dedicated sidebar page (`Route::Achievements`, `Ctrl+5` / `⌘5`) summarizing achievements across the entire library, one-shot deep-link navigation (`open_game_achievements`, `crates/feature-game/src/page/info.rs`), memoized icon-path & short-date caches (`LruImageCache(512)`), and direct `.overflow_y_scroll().track_scroll(&self.scroll)` + `.vertical_scrollbar(&self.scroll)` for smooth scrolling.
* **Permanent Local Achievement Vault & Manual Edit Mode** (`crates/services/src/achievements.rs`, `crates/feature-game/src/page/achievements/render.rs`, `rows.rs`, `crates/feature-game/src/page/mod.rs`)
  * *Why:* Uninstalling a game (especially non-Steam, DRM-free, or recomp titles) could wipe its local achievement state from view, and offline/untracked unlocks had no way to be corrected manually.
  * *What:* Permanent vault under `%APPDATA%\irori\achievements\` (`vault/`, `manual_overrides.json`, plus 10 rotating backups) so earned achievements never regress, paired with an **Edit Unlocks** mode (**Mark Unlocked / Relock**) on the game page.
* **Optional Achievement Watcher Next Snapshot Fallback** (`crates/services/src/achievements.rs`, `crates/store-recomp/src/achievements.rs`, `crates/feature-stats/src/achievements_hub/mod.rs`)
  * *Why:* For uninstalled or recomp games where live store/file APIs don't return full schema/rarity/icons, Achievement Watcher Next already maintains a local library snapshot; reading it opportunistically fills those gaps with zero setup.
  * *What:* Reads standard `%APPDATA%\Achievement Watcher Next\cache\library_snapshot\library.json` when present and gracefully no-ops when AW Next isn't installed.
* **Xbox Achievements Rarity & Contract v4** (`crates/xbox/src/api.rs`, `crates/store-xbox/src/launch.rs`)
  * *Why:* Xbox Live's older achievement contract omitted achievement rarity percentages and rarity tiers, leaving Xbox games without rarity pills compared to Steam.
  * *What:* Requests Xbox achievements contract `"4"` and parses `rarity.currentPercentage` and `rarity.currentCategory`.
* **ReXGlue & COGBox Local Achievement Catalogs** (`crates/file-achievements/src/rexglue.rs`)
  * *Why:* Static recompilations using ReXGlue or COGBox only showed raw IDs or missing icons because their local catalog formats (`catalog.tsv` / `catalog.txt`) weren't parsed.
  * *What:* Parses COGBox `achievements/<TITLE_ID>/catalog.txt` and ReXGlue `cache/achievements/catalog.tsv` with local PNG icon resolution.

### Branch 3: `v1.7.1-mods` (Full Modded `v1.7.1`)

Includes everything in **`feat/backloggd`** and **`feat/achievements`** above, plus 31 additional commits across these areas:

* **Windows Smooth Mouse-Wheel Scrolling** (`crates/gpui-pre-windows/src/events.rs`, `crates/gpui-pre/src/gestures.rs`, `crates/gpui-pre/src/elements/div.rs`)
  * *Why:* Standard Windows mouse-wheel notches (`3 lines` ≈ `54px`) felt slow and stepped/jittery on tall desktop views compared to modern browsers and launchers, while touchpad/pixel deltas already scrolled smoothly.
  * *What:* `2.4x` Windows wheel multiplier paired with frame-rate-independent exponential smooth scrolling (`window.on_next_frame`) for discrete `ScrollDelta::Lines` wheel notches (immediate 14% first step, instant direction-reversal cancel, while leaving `ScrollDelta::Pixels` / trackpads 1:1 instant).

* **Big Picture — Netflix-Style Spotlight Landing Tab** (`crates/feature-bigpicture/src/view/landing.rs`, `input.rs`, `mod.rs`, `crates/ui-bigpicture/src/look.rs`)
  * *Why:* Wanted a relaxed, couch-friendly "attract/discovery" landing view that showcases your library like a streaming app without immediately trapping focus in a dense grid—and pressing Back/Esc from Home or Spotlight should cleanly return to desktop instead of feeling stuck.
  * *What:* Neutral Spotlight landing tab with a configurable game pool, 10s auto-cycle carousel (reset on manual page change), left/right edge arrows, preloaded next-game descriptions, immediate backdrop trailer playback, Down-press reveal for **Play/Install / Details / Trailer** with controller-aware glyphs, and Esc/Back to desktop.
* **Big Picture — Home Showcase, Navigation & Clearlogo Polish** (`crates/feature-bigpicture/src/view/home.rs`, `showcase.rs`, `chrome.rs`, `chrome/hints.rs`, `ambient.rs`, `ambient_prefetch.rs`, `crates/feature-bp-overlay/src/quick_access/`)
  * *Why:* Fast scrolling previously fired redundant trailer/description fetches causing stutter; shelf pills were clipping against the top bar; the Showcase footer duplicated on-screen action buttons and pushed hero info too high; glow effects clipped at card edges; wide vs tall clearlogos rendered at wildly inconsistent visual weights; and users had no neutral focus state to pause noisy trailers.
  * *What:* Neutral HeaderBar focus to pause trailers; debounced & cancellable trailer/description lookups; compacted shelf tabs and trimmed top bar height; removed redundant Showcase footer/hints and anchored hero info closer to bottom; removed Play icon on Home Showcase buttons for consistent controller-only glyphs; fixed Showcase glow clipping; removed dashboard tags and prioritized user metadata descriptions; added smart aspect-balanced clearlogo scaling + **Logo scale** stepper in Quick Access.
* **Big Picture & Desktop — Trailers & Media Playback** (`crates/media-hls/src/ytdlp.rs`, `crates/extras/src/igdb/`, `crates/services/src/custom_trailers.rs`, `crates/ui/src/trailer_picker.rs`, `crates/ui/src/ambient_media/preview.rs`, `crates/ui/src/animated_backdrop.rs`)
  * *Why:* Non-Steam, console, and emulated games had no Steam trailer URLs; sometimes an auto-picked trailer was wrong (e.g. DLC or teaser) with no way to override it; persistent UI chrome obscured trailers during prolonged viewing; and `ffmpeg` hung on Windows WASAPI named pipes without `-y`.
  * *What:* IGDB/YouTube trailer fallback via `yt-dlp`, desktop **"Choose preview trailer"** picker modal per game, 12s UI auto-fade during trailer playback (restoring on loop), and `-y` passed to `ffmpeg` for reliable Windows audio.
* **Native Riot Games Launcher Support** (`crates/store-launchers/src/riot.rs`, `scan.rs`, `store_impl.rs`)
  * *Why:* Riot titles (League, Valorant, etc.) weren't auto-discovered, and aggressive process-inspection techniques conflict with Riot Vanguard.
  * *What:* Native Riot Games discovery, Vanguard-safe process tracking, and custom Riot fist icon.
* **Playtime & Stats Enhancements** (`crates/feature-stats/src/playtime_dialog/`, `crates/feature-stats/src/stats/`, `crates/services-backups/src/manual_sessions.rs`)
  * *Why:* Logging historical playtime from before using Irori (or multi-week console playthroughs) was tedious with single-date/raw text entry and hard to visualize or edit afterward.
  * *What:* Calendar & month-range manual playtime picker, span bars, and quick-edit buttons across Stats Overview and Sheet views.
* **Artwork Picker, Square 1:1 Slot & Animated Media Fixes** (`crates/ui/src/art_picker.rs`, `crates/ui/src/art_slots.rs`, `crates/feature-settings/src/artwork/render.rs`, `crates/feature-import-dialogs/src/dialogs/steamgrid.rs`, `crates/services/src/art_cache/encode.rs`, `crates/feature-import-dialogs/src/dialogs/steamgrid/parts.rs`)
  * *Why:* Square 1:1 library mode had an `art_square` field in metadata but no **Square** tab in the per-game Artwork editor to view, pick, or clear it; and animated SteamGridDB WebP/APNG/WebM assets either failed to decode, showed broken thumbnails, or cluttered the Art Picker with noisy pills.
  * *What:* Adds the **Square** tab to the per-game Artwork/Media editor wired into the SteamGridDB `ArtKind::Square` picker; decodes animated WebP/APNG first frames, previews on hover, declutters Art Picker pills, uses `image.url` for animated SteamGridDB thumbs, and decodes `.webm` via `ffmpeg` fallback.
* **Desktop UI, Store Icons & Personal Fork Identity** (`crates/ui/src/components/store_logo.rs`, `store_badge.rs`, `crates/feature-library/src/view/`, `Cargo.toml`, `assets/brand/irori-mark.svg`, `packaging/irori-modded.ico`, `crates/irori/build.rs`)
  * *Why:* **Other**, **Recomp**, and **Xbox** games lacked crisp store marks and white logos washed out on bright covers without a top-left vignette; popup submenus clipped off-screen when opened near window edges; and running a personal modded build alongside official Irori on Windows needed a distinct icon and app identity to avoid taskbar/shortcut collisions.
  * *What:* Built-in & custom SVG store icons for Other/Recomp/Xbox with full-card tight top-left hover vignette; popup submenu edge-flipping *(currently done by vendoring `crates/gpui-component/` in `Cargo.toml` in `067e947a`)*; and *(fork-only)* blue-flame nightly icon + separate Windows identity (`295f5fb2`).

---

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/tour/intro-still.webp">
    <img src="docs/tour/logo.webp" width="876" alt="Irori. A sword lands in the logs and lights a bonfire beneath a starry sky.">
  </picture>
</p>

<h3 align="center">One library. Every game you forgot you owned.</h3>

<p align="center">
  <a href="https://github.com/irori-app/irori/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/irori-app/irori?color=ff6b2c&label=release"></a>
  <a href="https://github.com/irori-app/irori/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/irori-app/irori/total?color=ff6b2c&label=downloads"></a>
  <a href="https://github.com/irori-app/irori/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/irori-app/irori?color=ff6b2c"></a>
  <a href="LICENSE"><img alt="License GPL-3.0-or-later" src="https://img.shields.io/badge/license-GPL--3.0--or--later-ff6b2c"></a>
</p>

<p align="center">
  <a href="#download"><b>Download</b></a> ·
  <a href="#your-library-organized"><b>Take the tour</b></a> ·
  <a href="#big-screen"><b>Big Screen</b></a> ·
  <a href="#graphics-and-performance"><b>Graphics &amp; performance</b></a> ·
  <a href="#light-on-your-pc"><b>Benchmarks</b></a> ·
  <a href="https://irori.app/docs/getting-started/"><b>Guides</b></a> ·
  <a href="https://discord.gg/SxqY7ExZxY"><b>Discord</b></a>
</p>

You remember the game. Was it on Steam? GOG? In that bundle you bought three summers ago?

**Irori** is a free, open-source game launcher for Windows, Linux and macOS. Bring your PC games, emulated games and native ports together, find a title and press **Play**.

<p align="center">
  <img src="docs/tour/hero.webp" width="900" alt="Opening Big Screen from the desktop library and browsing Elden Ring, Cyberpunk 2077 and Horizon Zero Dawn.">
</p>

## Download

| Where do you play? | Start here | More options |
| --- | --- | --- |
| Windows | [Installer](https://packages.irori.app/download/windows-setup/) | [Portable ZIP](https://packages.irori.app/download/windows-portable/) |
| Linux | [AppImage](https://packages.irori.app/download/linux-appimage/) | [Package managers](INSTALL.md#linux) |
| Steam Deck or Bazzite | [Flatpak bundle](https://packages.irori.app/download/linux-flatpak/) | [Install in Desktop Mode](INSTALL.md#flatpak-and-steam-deck) |
| macOS | [Apple silicon](https://packages.irori.app/download/macos-arm64/) | [Intel](https://packages.irori.app/download/macos-x86_64/) |

The Windows and Linux links above are for x64. [All downloads, including ARM64](https://github.com/irori-app/irori/releases/latest) · [Verify your download](SECURITY.md#verifying-release-artifacts) · [Installation guide](INSTALL.md)

> This tour follows `main` and includes a few previews. Screens use sample libraries, prices and play times. See the [latest release notes](https://github.com/irori-app/irori/releases/latest) for what's in your download.

<img align="right" alt="" width="38" src="docs/tour/library.svg">

## Your library, organized

Already using Heroic, Lutris, Bottles, Faugus Launcher, Playnite or ScummVM? Import your games and keep your setup.

Browse the covers in **Grid**, skim titles in **List** or use **Focus** to keep a game page open beside your shelf.

<p align="center">
  <img src="docs/tour/layouts.webp" width="805" alt="The View menu switches the same library from Grid to List to Focus, with Spiritfarer beside the covers.">
</p>

### What should we play tonight?

Make a **Smart Collection** called *Ready to play*. Give it one rule, **Installed**, and watch the list fill up. Install another game tomorrow and it joins automatically.

<p align="center">
  <img src="docs/tour/collections.webp" width="750" alt="Adding the Installed rule to Ready to play finds 12 games before the collection is saved.">
</p>

Know the name? Press <kbd>Ctrl</kbd> + <kbd>K</kbd>, type a few letters and open the game's actions. Try it with a setting or a command, too.

<p align="center">
  <img src="docs/tour/search.webp" width="780" alt="Typing Spirit narrows the command palette to Spiritfarer. The actions menu offers Play, Show and Add to favorites.">
</p>

<details>
<summary><b>Where did that cover come from?</b> Choose your artwork and metadata sources.</summary>

When a store leaves a gap, Irori checks other sources for artwork and game details. Move your favorite source up the list, refresh your library or drop in a cover of your own.

<p align="center">
  <img src="docs/tour/artwork.webp" width="730" alt="GameDB moves above IGDB in Source priority. Irori saves the new order and offers to refresh the library.">
</p>

</details>

<img align="right" alt="" width="38" src="docs/tour/stores.svg">

## Your stores, side by side

Your installed **Steam** games show up automatically. Sign in with Steam Guard or a QR code to see the rest of your library, including games shared through Steam Families.

**[Aurelia](https://github.com/Drackrath/Aurelia)** is an optional, unofficial Steam client. Sign in to Aurelia to install, update and launch supported Steam games, sync Steam Cloud saves and subscribe to Steam Workshop items right in Irori.

To set it up, open **Stores** → **Steam** and select **Configure** next to **Aurelia**. Games with Valve Anti-Cheat (VAC) or other active anti-cheat software still launch through the official Steam client.

<p align="center">
  <img src="docs/tour/steam.webp" width="850" alt="Opening the optional Aurelia settings in Stores, with all ten store connections visible beside Steam.">
</p>

Install supported games directly from **Epic Games**, **Battle.net**, **GOG**, **Amazon Games** (Prime Gaming), **ZOOM Platform**, **itch.io** and **Game Jolt**.

<p align="center">
  <img src="docs/tour/battlenet.webp" width="800" alt="Battle.net connected in Stores with Direct downloads available.">
</p>

| More places to find your games | What you can do in Irori |
| --- | --- |
| **Xbox**, **Microsoft Store** and **PC Game Pass** | On Windows, launch games installed through the Xbox app or Microsoft Store. On Linux, install and play supported titles with Proton and the Nexus Runtime. |
| **EA app**, **Ubisoft Connect**, **Rockstar Games Launcher** and **TapTap** | Find and launch installed games. Each launcher handles its own updates. |
| **PlayStation Network (PSN)** | See the PS4 and PS5 games you've played and your playtime for each. This connection is read-only. |
| **RomM** | Sync your catalog and download ROMs from your own server. |

Own a game twice? Pick which copy to install this time without changing your usual store preference.

<p align="center">
  <img src="docs/tour/stores.webp" width="745" alt="The installer switches from the GOG copy of Bō: Path of the Teal Lotus to Epic Games.">
</p>

<details>
<summary><b>Is that really a deal?</b> Narrow a sale down to your favorite stores.</summary>

**Deals** uses IsThereAnyDeal to compare prices across official stores. Filter by store, region or budget, then open a game to check its price history.

<p align="center">
  <img src="docs/tour/deals.webp" width="775" alt="Selecting Steam in the Deals filters narrows a sample sale to Steam offers.">
</p>

You can also follow release dates and patch notes in **News**. **Downloads** handles direct links, torrents and magnet links, with support for pausing and resuming transfers.

</details>

<img align="right" alt="" width="38" src="docs/tour/couch.svg">

## Big Screen

Put your feet up. Pick a game with your controller and linger on the cover to watch its trailer.

<p align="center">
  <img src="docs/tour/trailer.webp" width="825" alt="The selected game starts a trailer above the Big Screen carousel.">
</p>

Got an evening or a whole weekend? Open a game to see how long the main story takes and how much time the extras might add. The new **Overview** and **Details** tabs are in preview.

<p align="center">
  <img src="docs/tour/bigscreen.webp" width="830" alt="The Spiritfarer page shows main story and completion times, then switches to install details.">
</p>

On Linux, the optional `irori-session` package lets you start Big Screen straight from the login screen.

### While you're playing

Can't hear your friends over the boss fight? Open **Quick Access** and turn down just the game. The in-game overlay is available on Windows and supported Linux sessions. Here's a preview of the five tabs on Linux.

<p align="center">
  <img src="docs/tour/overlay.webp" width="365" alt="Quick Access on Linux cycles through Session, Performance, Audio, Controllers and System.">
</p>

<details>
<summary><b>Try a different frame limit for one session</b></summary>

In the Quick Access preview, open **Performance** and pick a frame limit in a supported Gamescope session. Your saved game profile stays as it was.

<p align="center">
  <img src="docs/tour/fps.webp" width="486" alt="The Gamescope frame limit changes from 30 to 45, 60 and 90 FPS before returning to 60.">
</p>

</details>

<img align="right" alt="" width="38" src="docs/tour/retro.svg">

## Bring out the cartridges

Add a folder of ROMs and browse by system. Irori helps you set up emulators and check for missing BIOS files. Switch from box art to cartridges and discs in **Emulated**. In Big Screen, the artwork sits beside the game's logo when available.

<p align="center">
  <img src="docs/tour/cartridges.webp" width="41%" alt="Mario Kart 64 and Super Smash Bros. shown as Nintendo 64 cartridges in the desktop library.">
  <img src="docs/tour/retro.webp" width="56%" alt="The Big Screen carousel and game pages pair each Nintendo 64 logo with its cartridge.">
</p>

### Wait, there's a PC port?

Open **Stores** and choose **Recomp**. The **Quiver** catalog adds more games and native ports alongside **RecompLauncher**. Filter by platform and check which projects need files from an original copy you own.

<p align="center">
  <img src="docs/tour/quiver.webp" width="825" alt="In the combined Recomp catalog, the Nintendo filters narrow the list to Nintendo 64 and Switch.">
</p>

<img align="right" alt="" width="38" src="docs/tour/mods.svg">

## Just one more mod

Pick a game and open **Mods** to browse **GameBanana**, **Nexus Mods**, **Steam Workshop** and **Thunderstore**. Sources vary by game. For Steam Workshop, install and enable **Aurelia** under **Stores** → **Steam**.

Trying a Nexus Mods collection? Check the required files, pick the extras you want and give the collection its own profile.

<p align="center">
  <img src="docs/tour/nexus.webp" width="792" alt="Choosing two optional mods and a clean profile for an example Nexus Mods collection.">
</p>

<details>
<summary><b>Day trips or night walks?</b> Switch mod profiles without rebuilding your load order.</summary>

One profile has a map and quieter rivers. The other adds roadside lanterns and a sky full of stars. Pick a profile and choose **Play modded**, or take the original game for a spin with **Play vanilla**.

<p align="center">
  <img src="docs/tour/mods.webp" width="758" alt="Switching from Day trips to Night walks enables two more mods and changes the load order.">
</p>

Drag mods to change the load order, then fine-tune their settings.

</details>

## Graphics and performance

Want a tiny FPS counter in one game and a graph of frame times in another? Open **FPS Overlay** in the game's settings and choose **Custom**. Your other games keep their usual settings.

| Platform | What you can do |
| --- | --- |
| Linux | Pick the stats, colors and size of your **MangoHud** overlay. With **Gamescope**, you can also set the resolution, scaling and frame limit per game. |
| Windows | Show frame times, CPU and GPU usage with **RivaTuner Statistics Server (RTSS)**. Install and start RTSS separately. |
| macOS | Turn on Apple's **Metal HUD** to check frame rates in games that use Metal. |

<p align="center">
  <img src="docs/tour/fps-overlay.webp" width="704" alt="Switching Spiritfarer to a custom MangoHud overlay and resizing the stats in the Linux preview.">
</p>

### Frame generation

What does **2×** mean? In this Linux preview, **MAKO** adds one extra frame (orange) between each pair of frames the game draws (blue). The preview uses sample data so you can try different frame rates before you launch the game.

<p align="center">
  <img src="docs/tour/frame-gen.webp" width="704" alt="Selecting MAKO at 2x in Frame generation, then trying sample rates of 45, 90 and 60 FPS.">
</p>

On Linux, you can also use **LSFG-VK** with your Steam copy of Lossless Scaling, **AFMF** on supported AMD cards or **NVIDIA Smooth Motion** on compatible GeForce RTX cards.

For supported Windows games, **OptiScaler** lets you switch between DLSS, FSR and XeSS upscaling and adjust frame generation. Try **ReShade** to change the look of a game, or **RenoDX** to add or improve HDR in supported single-player games.

<img align="right" alt="" width="38" src="docs/tour/sync.svg">

## Make it yours

Pick a palette and see how it looks on your own shelf. [Theme and layout packs](docs/EXTENSIONS.md) can change fonts, icons, controller prompts and sounds, too.

<p align="center">
  <img src="docs/tour/themes.webp" width="648" alt="The library preview changes as Catppuccin, Solarized and Gruvbox palettes are selected.">
</p>

<details>
<summary><b>Give your games a soundtrack</b> and pick your own preview videos.</summary>

Open **Edit details** and drop a video into **Preview video**. Add a theme song for the game, or give an entire collection its own music.

<p align="center">
  <img src="docs/tour/game-media.webp" width="600" alt="Adding Preview.mp4 to Mario Kart 64 in Edit details, next to the Theme music field.">
</p>

</details>

<details>
<summary><b>Try the Steam Controller's right pad as a trackball</b></summary>

Set up buttons and sticks for SDL controllers or tune a layout for one game. On the original Steam Controller, try using the left trigger to turn on gyro aiming and a grip to reach a shoulder button.

<p align="center">
  <img src="docs/tour/controller.webp" width="815" alt="Steam Controller settings for trackball movement, left trigger gyro aiming and a grip button.">
</p>

</details>

### New computer, same favorites

Connect **Google Drive** to sync favorites, playtime, artwork and portable game settings. Store sign-ins and install paths stay on each computer. If **Continue with Google** is disabled, check **Advanced** for the Google client ID your build needs. You can also sync through a folder, WebDAV or rclone.

<p align="center">
  <img src="docs/tour/sync.webp" width="637" alt="Selecting Google Drive in Saves and backup, then choosing to sync artwork links and files.">
</p>

For save files, use supported store cloud saves or back them up with Ludusavi. For streaming, sync your library to Sunshine or Apollo and play through Moonlight.

## Light on your PC

Irori is written in Rust and runs without a bundled browser. Here's how much memory and CPU **Irori 1.6.5** used with the library open on Linux. Each figure is the median of three runs.

| Library | Memory | Processes | Idle CPU |
| --- | ---: | ---: | ---: |
| Empty | 112.4 MiB | 1 | 0.00% |
| 300 sample games with artwork | 127.6 MiB | 1 | 0.03% |
| 1,000 sample games with artwork | 130.9 MiB | 1 | 0.07% |
| 1,431 games from multiple stores | 145.5 MiB | 1 | 0.23% |

With the 1,431-game library, CPU usage dropped to 0.00% once background activity settled.

[Benchmark results and test setup](docs/BENCHMARKS.md#irori-165) · [Full feature list](https://irori.app/features/)

## Help and privacy

[Read the guides](https://irori.app/docs/getting-started/), [ask on Discord](https://discord.gg/SxqY7ExZxY) or [report a bug](https://github.com/irori-app/irori/issues).

Irori has no ads, paid tiers or telemetry. [Security and privacy](SECURITY.md) explains how Irori stores credentials, which services it contacts and how to report a vulnerability privately.

## Building

[Build from source](INSTALL.md#build-from-source) · [Build with Nix](INSTALL.md#with-nix) · [Architecture](docs/ARCHITECTURE.md) · [Development guide](AGENTS.md)

## Contributors

Translations, bug reports and testing are welcome. See the [contributing guide](CONTRIBUTING.md) and our [code of conduct](CODE_OF_CONDUCT.md).

<a href="https://github.com/irori-app/irori/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=irori-app/irori" alt="Irori contributors" />
</a>

## License

[GPL-3.0-or-later](LICENSE) · [Third-party notices](THIRD-PARTY-NOTICES.md) · [irori.app](https://irori.app/)
