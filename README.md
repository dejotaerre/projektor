# Projektor

**Your movies, series and music videos in one place. Enjoy them on Linux or stream to compatible TVs and TV boxes.**

Rust · GTK4 / libadwaita · libmpv · SQLite

[Español](docs/README.es.md) · [Português (Brasil)](docs/README.pt-BR.md) · [API setup guide](docs/API_KEYS.md) · [License notices](THIRD_PARTY.md)

> **Early preview — source release.** Developed and tested on CachyOS with GNOME. Other distributions and Cast receivers need testing. No prebuilt packages are provided yet.

![Projektor home: featured movie and local library](docs/images/home.png)

## Before you start: optional online services

**No API keys are required to play your local files.** For the complete online experience, configure your own credentials:

| Service | Enables | Without a key |
| --- | --- | --- |
| TMDB | Online identification, artwork, descriptions and people biographies | Playback and local/NFO metadata still work |
| OpenSubtitles.com | Automatic subtitle downloads when an exact match is available | Existing external and embedded subtitles still work |

Projektor includes **no shared API keys**. You do not need to program: follow the illustrated, plain-language instructions below, paste the key into Settings, then click **Save key** and **Test connection**.

**[Set up TMDB and OpenSubtitles step by step →](docs/API_KEYS.md)**

The services have their own terms, quotas and availability. Creating a key does not guarantee that every title has artwork or matching subtitles. The automatic subtitle downloader currently searches **Spanish only**, regardless of interface language. The integration uses **OpenSubtitles.com**, not the legacy OpenSubtitles.org API.

## What you can do

- Browse movies, series, music videos, favorites and sagas. Audio-only music is currently hidden from the main menu and title search; existing library records are preserved.
- Scan local folders and mounted NAS shares into your own SQLite catalog. A background scanner periodically detects new videos after file copying stabilizes, even with the window closed.
- Identify new movies and series with TMDB; correct an incorrect identification manually.
- Use Spanish, English or Brazilian Portuguese UI. Metadata downloads prioritize the chosen UI language and fill missing fields from English. Previously imported metadata is preserved.
- Choose **English titles**, metadata-language titles or original titles independently of the UI language.
- Resume playback, see progress in Continue watching, mark titles watched/unwatched and hide entries without deleting media.
- Customize subtitle font, size, border, shadow and position; preview changes and save title-specific preferences. Remember audio/subtitle track choices per title.
- Open actor/director profiles and browse their movies in your library; filter by genre.
- Cast to a compatible Google Cast receiver. A per-user background service keeps playback running after the window closes and lets you reconnect to control it.
- With autoplay enabled: continue existing ordered collections, follow episode order across seasons, or choose a movie recommendation from your library.

![Movie details, track selectors and cast](docs/images/movie.png)

## Build and install

Requirements: **Rust 1.92+**, Cargo, GTK4 **4.12+**, libadwaita **1.6+**, libmpv development files, EGL/OpenGL, libclang, pkg-config, a C toolchain, Python 3, FFmpeg/ffprobe and PyChromecast. Background scanning and Cast require systemd user services. No web browser is embedded in the player.

These steps are for **Arch Linux / CachyOS**. This preview must be compiled (turned from source code into an executable); there is no downloadable installer yet. Other distributions require compatible dependencies and have not been validated.

Open your desktop's **Terminal** application. Paste one command at a time, press Enter, and wait until the command prompt returns before continuing. If a command fails, stop there and read the error.

**1. Install the tools and libraries** (Internet access required):

```sh
sudo pacman -S --needed base-devel rust gtk4 libadwaita mpv clang pkgconf python python-pychromecast ffmpeg git
```

If asked, enter your Linux password; no characters may appear while typing it. Review and confirm the package installation. Only this step uses administrator permissions.

**2. Download Projektor**, then enter its folder:

```sh
git clone https://github.com/dejotaerre/projektor.git
cd projektor
```

**3. Build the application:**

```sh
cargo build --locked --release
```

The first build downloads dependencies and can take several minutes. Wait for a successful `Finished` message. If it reports an error, do not proceed to installation.

**4. Install for your user** (without `sudo`):

```sh
python3 scripts/install.py
```

Expect an `Installed:` message. Open **Projektor** from your desktop's application menu. If it is not listed yet, launch it from the terminal:

```sh
~/.local/bin/projektor
```

Keep the downloaded source folder for future builds. API keys are entered inside Projektor, never in these terminal commands.

To run without installing:

```sh
cargo run --locked --release
```

## First run

1. Open **Settings** with the gear icon at the top, then choose **Libraries**.
2. For online artwork and information from the first scan, configure the optional services first using the [setup guide](docs/API_KEYS.md).
3. Choose a content category, click **Add folder…**, and select the folder containing your media. Repeat for additional folders. Mount NAS shares first and check that your file manager can open them: Projektor does not configure SMB/NFS credentials or mount remote disks.
4. Click **Scan libraries**. When finished, close Settings and open a title to play it.
5. To cast, use the Cast icon and select a compatible receiver on the same network.

The public app starts with an empty catalog. Screenshots show a development library; movies, artwork databases, user history, API keys and collections are **not bundled**.

![Settings with language and accent choices](docs/images/settings.png)

## Playback controls

| Action | Control |
| --- | --- |
| Pause / resume | Space or single click on video |
| Full screen | F / F11 or double click on video |
| Seek | Left / Right: 10 seconds; Shift + Left / Right: 30 seconds |
| Volume | Up / Down |
| Mute | M |
| Cycle audio / subtitles | A / S |
| Back to library | Escape |
| Next / previous title | N / P |
| Seek to 0–90% | Numeric keypad 0–9 (Num Lock on) |
| Subtitle delay | Z / X: 0.1 s; Shift + Z / X: 1 s |
| Raise / lower subtitles | Ctrl + Up / Down |
| Cycle aspect ratio | V / Shift + V |
| Save a frame | F12 |
| Playback statistics | Ctrl + I |
| Help over the video | F1 / ?; close with Esc, F1, ? or × |

During playback, move the pointer to reveal the controls and use the **Cast icon at the top, beside Settings**. It opens the device picker with the current position and compatible audio/subtitle tracks selected. Local playback pauses once the receiver confirms playback; cancelling the picker leaves local playback running. An existing Cast session opens its controls instead.

Controls stay visible in normal or maximized windows and hide after inactivity only in full screen; the OSD shows playback changes. The language setting applies to open windows when you save, without restarting playback.

### Overlays and live transparency

Help appears directly over the video. **Ctrl+I** toggles a compact statistics panel with graphical meters; drag its heading to move it and keep that position for future sessions. Settings opened during playback can also be translucent; settings opened from the library remain opaque.

In **Settings → General → Appearance**, help, statistics and playback settings each have an independent background transparency control. Changes preview immediately; **Save and apply** keeps them, while closing without saving restores the saved values. Text and controls stay opaque.

The following screenshots use a generated test video:

![Keyboard help over the video](docs/images/player-help.png)
![Compact playback statistics](docs/images/player-statistics.png)

### What plays next

Local playback follows episodes across seasons and movies within a saga. After the final movie of a saga, it can select a recommendation from your library. The next-title card shows artwork and a **cancelable countdown**, **10 seconds by default**, configurable from **Settings → General** (1–120 seconds).

Use the **clock icon** to mark where end credits start for the current title, or remove that mark. Local playback and Cast use the mark to start the countdown. Without a mark, they wait until playback ends. Cast's countdown and Cancel button are shown in Projektor's transmission controls, not as an overlay on the TV.

### Edit the current external subtitle

The subtitle icon beside the clock opens the selected external subtitle in your editor. The default is **Gaupol**, configurable in **Settings → Subtitles → External editor**. On Arch/CachyOS, install it with `sudo pacman -S gaupol`, or select another installed editor. Projektor reloads a changed external subtitle during local playback after the save stabilizes. Embedded subtitles must first be extracted to an external file; this button does not edit an MKV in place.

## Title menu and alternative subtitles

The **⋮** menu on posters and detail pages groups playback, casting, watched status, favorites, identification, media information and opening the file folder.

Choose **⋮ → Manage subtitles…** to list existing tracks and search OpenSubtitles by title or release name. Choose Spanish, English, Brazilian Portuguese or Portuguese, compare releases and select **Download**. More results loads the next page. Manual searches can find alternatives even when a subtitle already exists; unlike automatic exact-match downloads, synchronization must be checked by watching.

Each download uses the provider's quota and saves a separate subtitle file beside the video, without overwriting existing subtitles. The media folder must be writable. Close the dialog and select the new track when playing. This is a subtitle search/download manager, not an editor for subtitle text or timing.

![Subtitle manager (Spanish interface)](docs/images/subtitles.png)

## Casting and background playback

The PC serves a temporary HTTP media URL on the local network (TCP **8765**). The Chromecast fetches video from the PC; this is not desktop mirroring. Compatible files are served directly; other supported files are converted by FFmpeg for the receiver. Text subtitles are converted to WebVTT; image subtitles and ASS styling are not supported by this Cast path.

Closing the window keeps the Cast service alive. Reopen Projektor and use the Cast control to reconnect. **The PC must stay awake and the media share must remain accessible. Logging out or shutting down can stop playback.** Discovery uses the local network; guest Wi-Fi, client isolation or firewalls may prevent it. Not every TV box is a Google Cast receiver.

Casting may require temporary disk space. Session cleanup uses locks to protect active streams and removes abandoned session files when the service starts again. Media originals are not copied wholesale into the library. Subtitle downloads may create a matching sidecar file beside a video when the folder is writable; existing subtitles are preserved.

## Background library updates

After the first launch, the scanner starts automatically when you log in. Closing the window does not stop it. It checks for new movies, episodes and music videos about every 30 seconds after the previous check finishes, waits at least 60 seconds without file changes, and verifies the file before importing it. TMDB and subtitle lookups use your saved credentials and settings.

The PC must be awake, your user session active, and the folders reachable. Disconnected NAS folders remain in the catalog. The scanner does not delete or move original videos; matching subtitle downloads may add a new subtitle file beside a video. Audio/music folders still need a manual scan.

Use **Settings → Libraries → Scan in the background** to disable or enable it. Manual scanning remains available when disabled. Cast has its own service, so disabling scanning does not stop a transmission. To inspect the scanner from a terminal:

```sh
systemctl --user status projektor-library.timer
journalctl --user -u projektor-library.service -n 30
```

A completed scan service can show `inactive (dead)` between checks; the timer should show `active (waiting)`. Logs may contain private media paths: review them before sharing.

## Data and privacy

Configuration: `$XDG_CONFIG_HOME/projektor` (default `~/.config/projektor`).
Catalog, artwork and person caches: `$XDG_DATA_HOME/projektor` (default `~/.local/share/projektor`).
Logs, local backups and Cast state: `$XDG_STATE_HOME/projektor` (default `~/.local/state/projektor`).
Temporary Cast files: `$XDG_CACHE_HOME/projektor/cast`.

Credentials are stored locally in restricted-permission configuration files, **not encrypted in a secret vault**. Never attach those files, your SQLite database, or unreviewed logs to an issue. Online lookups send search information to the selected provider. Local playback does not need those online services.

## Limitations and contributing

This is an early preview, not a universal TV-box client or an Internet streaming server. Automatic identification deliberately leaves ambiguous matches for manual review. Existing metadata is not automatically translated when switching UI language. Background video scanning uses a systemd user timer, installed and enabled on the first application launch. Disable it in Settings → Libraries → Scan in the background. Music/audio folders still require a manual scan.

Before reporting a problem, include your distribution, desktop, app commit and a short reproduction. Remove private paths, keys and media URLs from logs. Do not upload movies or subtitle collections.

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked -- -D warnings
python3 -m unittest discover -s tests
```

## License and credits

Projektor's original source code is [MIT licensed](LICENSE). Dependencies and third-party artwork retain their own licenses. **MIT does not relicense libmpv, FFmpeg, metadata or movie artwork.** In particular, mpv/FFmpeg build options affect obligations for redistributed executables; see [third-party notices](THIRD_PARTY.md). This publication ships source, not a binary bundle.

![TMDB](resources/tmdb-logo.svg)

This product uses the TMDB API but is not endorsed or certified by TMDB.
Metadata and illustrative movie artwork: [The Movie Database](https://www.themoviedb.org/). Optional subtitles: [OpenSubtitles.com](https://www.opensubtitles.com/).

Projektor does not supply movies or grant rights to media. Use media you are entitled to access and comply with each provider's terms.

### Optional IMDb and Rotten Tomatoes ratings

Projektor can show TMDB, IMDb (out of 10) and Rotten Tomatoes critics scores (percent) separately when available. Extra ratings use **OMDb**, a different service from TMDB and OpenSubtitles. No OMDb key is needed for playback or existing imported scores.

1. Open [OMDb key registration](https://www.omdbapi.com/apikey.aspx), select **FREE** (currently 1,000 requests/day), enter your email and complete the form.
2. Follow the activation instructions in the email. Never post your key in GitHub issues or screenshots.
3. In Projektor, open **Settings → Libraries → Additional ratings · OMDb (optional)**. Paste the key, select **Save key**, then **Test connection**.
4. Select **Complete ratings** for your existing library. Each click handles up to 100 titles with IMDb IDs; repeat for larger libraries. Results are cached for 30 days. Newly identified titles query OMDb automatically when configured.

Coverage varies: a missing score is omitted, not shown as zero. OMDb content is licensed CC BY-NC 4.0; the app code’s MIT license does not relicense provider data.

### Optional MKV container information (Ctrl+I)

While playing a local `.mkv` file, press **Ctrl+I** to open playback statistics, then choose **MKV · mkvinfo**. The report opens in a scrollable, selectable text view, so you can copy its contents. Reading runs in the background and does not pause playback.

Install **MKVToolNix** to enable this feature (`mkvinfo` must be in your PATH). On Arch Linux / CachyOS: `sudo pacman -S mkvtoolnix-cli`. If it is not installed, or the current video is not MKV, this option is hidden; playback still works normally. No API key is needed. The report is the normal `mkvinfo` output: container headers, tracks, chapters and tags present before the media clusters. It does not perform an exhaustive per-frame scan of the entire movie. The report uses the tool's English field names.
