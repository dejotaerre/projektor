# Third-party notices

The MIT license in this repository covers Projektor's original code and documentation, not all components linked or displayed by the application.

- GTK4, GLib and libadwaita: consult their LGPL licenses and the notices in the distributed versions. Rust bindings have their own licenses recorded in the package metadata.
- libmpv: mpv is GPL-2.0-or-later by default; an appropriately built subset can use LGPL-2.1-or-later. Linked dependencies can further affect distribution requirements. See [mpv Copyright](https://github.com/mpv-player/mpv/blob/master/Copyright). Do not assume a distribution's libmpv is an LGPL-only build.
- FFmpeg: licensing depends on the build configuration and enabled components. See [FFmpeg legal information](https://ffmpeg.org/legal.html).
- Rust dependencies: versions are recorded in Cargo.lock. Their individual licenses remain applicable.
- PyChromecast: retain its upstream MIT license when redistributing it.
- TMDB: data, artwork and logo are not licensed by this repository's MIT license. This product uses the TMDB API but is not endorsed or certified by TMDB. Follow [TMDB attribution and usage requirements](https://developer.themoviedb.org/docs/faq), including separate commercial-use conditions.
- OpenSubtitles.com: use is subject to its own API terms, quotas and account conditions. No API credentials or subtitle dataset are included.
- Screenshots show the application with a development library. Movie posters and images belong to their respective rights holders; they are illustrations of the UI, not bundled library content.

This initial publication contains source only. Before distributing executable packages, audit the actual libmpv/FFmpeg builds and comply with all applicable license, notice and source-availability requirements. The MIT license on Projektor's source does not remove those obligations.
