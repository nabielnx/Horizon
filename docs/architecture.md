# Architecture

Horizon is a single native Windows executable without a WebView, JavaScript
runtime or .NET runtime.

| Area | Main modules |
| --- | --- |
| Entry point, Win32 window, message loop and host geometry | `main.rs`, `window.rs` (`window/actions.rs`, `wndproc.rs`, `create.rs`, `edit.rs`, `frame.rs`), `host.rs`, `dpi.rs`, `layout.rs`, `shell_policy.rs`, `taskbar.rs` |
| Input, tooltips and native edit fields | `input.rs`, `tooltip.rs` |
| Direct2D/DirectWrite drawing, palettes, icons and surface tokens | `render.rs` (`render/glass.rs`, `glow.rs`, `images.rs`, `wave.rs`, `water.rs`, `shapes.rs`, `eyes.rs`, `design.rs`, `text.rs`, `glyphs.rs`), `surface.rs`, `icons.rs`, `settings/icons.rs`, `motion.rs` |
| Dusk companion rig, deformation and rendering | `mascot.rs`, `mascot/rig.rs`, `mascot/deform.rs`, `mascot/render.rs`, `assets/branding` |
| Page composition and interaction | `ui.rs`, `figma_ui.rs` (`figma_ui/music_page.rs`, `focus_page.rs`, `calendar_page.rs`, `dashboard_page.rs`, `sidebar.rs`), `tasks_ui.rs` (`tasks_ui/deadline.rs`, `compact.rs`), `shelf/ui.rs`, `focus/ui.rs`, `settings/ui.rs`, `spotify/ui.rs`, `assistant/ui.rs` |
| Local state and time-based features | `model.rs`, `settings.rs`, `calendar.rs`, `reminders.rs`, `focus.rs`, `startup.rs`, `i18n.rs` |
| Media sessions, artwork, audio and Spotify | `media.rs` (`media/session.rs`, `cover.rs`), `artwork.rs`, `cover_fallback.rs`, `audio.rs`, `spotify.rs` |
| Lyric requests and bounded persistence | `lyrics.rs`, `lyrics/disk.rs` |
| AI assistant (providers, attachments, dictation) | `assistant.rs`, `assistant/image.rs`, `assistant/voice.rs` |
| System monitor and power status | `monitor.rs` (`monitor/gpu.rs`, `draw.rs`), `power.rs` |
| File shelf | `shelf.rs` |
| Offscreen fixtures and verification | `probes.rs`, `polish_checks.rs` |

The Win32 message pump owns the window and renderer. Background work retrieves
media/lyrics and decodes previews; rendering and interaction updates stay on
their owning UI thread. `unsafe` Win32/COM calls require attention to handle
lifetime, thread affinity and buffer validity.

The companion shares the existing animation clock and visibility policy. Its
geometry and brushes are retained per render target; a two-bone arm solve,
anchored breathing torso and delayed head/wrist gestures produce its poses.
The editable brand SVG also produces the committed multi-size
ICO. Cargo embeds that icon as a PE resource without additional runtime files
or build dependencies. See [branding](../assets/branding/README.md).

Settings and feature data are serialized locally. Saves flush a temporary file,
preserve a backup and use Windows replacement semantics. Lyrics have a separate
bounded cache. External service failure must not prevent the local UI from
working. See [privacy](../PRIVACY.md) for data and network behavior.

`i18n.rs` and the embedded English catalog localize application-owned copy.
Formatted copy uses checked Rust format branches, preserving user values;
native edit cues refresh without overwriting input. Language changes require
no network or restart. Nine optional opacity overrides fall back to the saved
base opacity; editing the all-surfaces value explicitly clears the overrides.
The embedded common-controls v6 manifest enables cue-banner support for EDIT.

Lyrics use an eight-second per-lookup network budget with phase timeouts
recomputed from the remaining time. Transport errors allow the next search
route; provider errors and Retry-After stop the lookup. An incomplete lookup
never enters the negative cache. Current-track diagnostics retain at most five
route timings/statuses, without lyric text. Successful lyrics remain on disk
for up to 30 days (256 records/8 MiB), independently of the 32-record/2 MiB hot
memory cache. Cache history is merged on write and hydrated on demand.

Technical debt includes very long functions (`window::action`, `window::wndproc`, `Media::start`, `draw_tasks` and `draw_monitor`),
coexisting legacy/Figma paths, and version-specific diagnostic output names.
Split these incrementally with fixture coverage. See [design notes](../FIGMA-IMPLEMENTATION.md)
for current geometry and rendering choices.
