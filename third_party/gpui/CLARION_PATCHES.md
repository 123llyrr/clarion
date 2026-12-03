# Clarion GPUI patch record

Base: the published `gpui` **0.2.2** crate from crates.io (Apache-2.0).
The workspace pins `=0.2.2` and `[patch.crates-io]` selects this directory.
Retain the upstream license, production sources, tests and normalized manifest.
Clarion omits the upstream example executables and their demo media; neither the
normalized manifest nor its original-form companion declares example targets.
The Apache-2.0 attribution for the adapted Shell text input remains in
`../../clarion-shell/src/input.rs`; the upstream license remains here.
Production shaders and build resources are retained.

Clarion additions:

- `interactive.rs`: public `ExternalPaths::new` so embedders and tests can
  construct file-drop payloads without exposing GPUI internals.
- `window.rs`: `Frame::clear` also drops the query-only `debug_bounds` map.
  Frames are reused, so without this `VisualTestContext::debug_bounds` kept
  reporting selectors from earlier frames after their element was removed.
- `platform.rs` / `window.rs` / `platform/linux/wayland/{window,client}.rs`:
  `start_file_drag`, a native `wl_data_device.start_drag` source offering
  `text/uri-list` (plus plain text paths) for files dragged out of the Shell.
  The request uses the tracked pointer-press serial and the dragging window's
  surface, advertises `copy` and `move` so targets pick the cursor (and drop
  semantics) they mean, and builds a `wl_shm` drag-icon surface from the
  supplied `FileDragIcon` so the file follows the pointer. The
  `wl_data_source` and icon stay alive until `dnd_finished`/`cancelled`, at
  which point the origin window receives `PlatformInput::FileDragEnded` (a
  `FileDragEndedEvent` routed to mouse listeners) — the only completion signal
  a Wayland drag source gets. Platforms without drag support return `false`,
  so the Shell can keep its in-process drag layer.
- `platform.rs` / `platform/linux/{platform,wayland}.rs` / `platform/mac` /
  `platform/windows`: `CursorStyle::{DragMove,DragNoDrop}` for the two drag
  semantics GTK distinguishes (plain move pointer and refused drop); the
  existing `DragCopy` now prefers the theme's `dnd-copy` glyph, the same family
  Nautilus uses. While a native drag runs, the Wayland client filters
  `set_cursor_style` (the origin surface keeps receiving motion and its hover
  hit-testing would otherwise restore the arrow) and instead mirrors the
  negotiated action from `wl_data_source.action` — `copy` becomes the plus
  cursor, `move` the plain pointer, anything else the refusal cursor. The
  arrow returns once `dnd_finished`/`cancelled` clears the source.
- `platform.rs`: public `WindowKind::LayerShell` and copyable role options.
- `platform.rs` / `window.rs` / `platform/linux/wayland/window.rs`:
  `set_glass_region`, a frosted shape independent of the input region. `None`
  falls back to the input region, so callers that only set one shape are
  unchanged. The Dock frosts only its resting tray while lifted icons stay
  clickable outside it. Region requests keep every rectangle up to the protocol
  encoder's bound: scanline masks (one row per rectangle for a tilted Dock
  label) reach a few hundred rectangles, and a tighter cap silently starves the
  shapes reported last.
- `platform/linux/wayland/client.rs`: optional layer-shell global, role event
  dispatch, output resolution, optional xdg parent selection, and an opt-in
  keep-alive policy for applications reopening windows after IPC commands.
- `platform/linux/wayland/window.rs`: mutually exclusive xdg/layer roles,
  layer configuration acknowledgement and resize, authoritative close, ordered
  destruction, and guarded xdg-only operations. Drawing waits for configure.
- `platform.rs` / `window.rs` / `platform/linux/wayland/window.rs`:
  `WindowParams::app_id` carries `WindowOptions::app_id` into window creation and
  the Wayland window sets it on the toplevel before its first surface commit.
  The initial configure therefore already carries the application id, so
  compositor window rules (for example, open-floating) apply to the first frame
  instead of the window being tiled once and resized afterwards.
- `platform/mac/window.rs`: exhaustive matching of the new kind as a normal
  window; the Clarion launcher itself requires Wayland.
- `platform.rs`: `PlatformInputHandler::selected_text_range` is marked
  `dead_code` on Linux/FreeBSD. Only the X11, macOS and Windows backends query
  it; the Wayland backend never does, so a Wayland-only build warned about it.
- Both manifests: optional `wayland-protocols-wlr` client dependency in `wayland`.
- `platform/blade/blade_renderer.rs`: `draw` asks the backend to retry a
  surface configuration whose swapchain the driver refused to create and skips
  the frame while none exists, instead of rendering into a missing swapchain.
  NVIDIA's Wayland WSI intermittently answers `vkCreateSwapchainKHR` with
  `VK_SUBOPTIMAL_KHR` and no handle while a fullscreen surface is created,
  which used to abort `clarion-shell`. The recovery itself lives in the
  vendored `blade-graphics` (`Context::recover_surface`).
- `platform/linux/wayland/window.rs` + `platform/blade/blade_renderer.rs`:
  a window that closes while a queued `resize` task is still pending no longer
  resizes a destroyed Vulkan surface. `WaylandWindow::drop` marks its state
  closed before tearing the renderer down; `set_size_and_scale` ignores late
  calls, and `BladeRenderer::destroy` latches a `destroyed` flag so stale
  resizes, transparency updates and frames are no-ops. Without this, closing a
  Dock preview and opening its menu in one update made NVIDIA's WSI dereference
  the freed `wl_surface` in `vkGetPhysicalDeviceSurfaceCapabilitiesKHR` and
  crash the Shell (SIGSEGV).
- `platform/blade/blade_renderer.rs`: the path rasterization targets (a
  window-sized intermediate texture plus the optional window-sized MSAA texture
  that resolves into it) are allocated on the first frame that actually draws a
  path and released on resize, instead of once per window at creation. The Shell
  draws vector paths only in popup silhouettes, the Control Center sheet, Dock
  folder labels and the settings check mark, so every at-rest window (desktops,
  bars, Docks) no longer pays for two full-window textures it never samples.
  The Shell's own unit (`resources/clarion-shell.service`) pins
  `ZED_PATH_SAMPLE_COUNT=1` for the remaining case: one open popup reallocates
  the pair at its full-output size, so a single sample keeps that at a quarter
  until the panel closes.
- `platform/blade/blade_renderer.rs`: `ZED_DISPLAY_SYNC` selects the swapchain
  presentation sync (`block`/`fifo`, `tear`/`immediate`, anything else is
  upstream's `Recent`). Upstream asks for MAILBOX and three images but leaves
  `max_image_count` at zero, so a driver is free to allocate a fourth
  full-window image for every window; FIFO is sized to the driver's minimum and
  stays tear-free, which is what Clarion's long-lived desktop, bar and Dock
  surfaces want. The variable exists so the image count can be A/B measured by
  restarting the Shell instead of rebuilding it.
- `platform/blade/blade_atlas.rs`: the atlas upload belt is retired after any
  single upload of 4 MiB or more and destroyed once that frame's sync point
  completes. `blade_util`'s belt recycles every staging buffer it allocates and
  sizes the chunk to the request, so a one-off full-screen image upload (the
  desktop wallpaper, 3839x2160 BGRA) pinned a full-screen `Memory::Upload`
  buffer in that window for the rest of the process's life; glyph and icon
  uploads keep their 64 KiB chunks as before. `GPUI_TEXTURE_TRACE=1` makes
  `blade_atlas.rs` log every atlas texture it creates and `blade_renderer.rs`
  log every surface extent and path intermediate, which is how the Shell's
  per-window texture inventory is measured from the journal.
- `platform/blade/blade_atlas.rs`: the default atlas texture is 512x512 instead
  of upstream's 1024x1024. The packer adds another texture when a tile does not
  fit, so no tile changes — only the reserved-but-empty tail shrinks. Measured on
  the Shell at rest (two desktops, two bars, two Docks): atlas memory fell from
  67.6 MiB to 54.4 MiB and process memory from 333 MiB to 317 MiB, at the price
  of 26 small textures instead of 12 large ones (more binding switches, of no
  consequence to a desktop shell that draws a few dozen images per frame).
- `platform/linux/wayland/client.rs`: `wl_registry::GlobalRemove` now drops the
  matching `wl_output` from the display and in-progress maps (tracked by
  registry name). The old TODO left a powered-off monitor in `cx.displays()`;
  after the monitor came back the Shell saw both the stale and the new output
  under one name, tore down and recreated that output's bar/Dock/desktop every
  heartbeat, and the repeatedly closed layer surfaces plus failed swapchains
  drove the Shell into an OOM kill. Removing the stale global lets
  `reconcile_outputs` settle on the new display once.
- `platform/linux/wayland/client.rs`: the event loop no longer swallows its
  final error. When the display connection dies (the compositor killed it
  after a protocol error), the process exits with status 1 so the user service
  restarts the shell instead of leaving a frozen desktop that `Restart=on-failure`
  would never relaunch.
- Manifest: `stacksafe` moves from `0.1` to `1.0`. The `0.1` macro pulled
  `proc-macro-error2`, whose private `proc_macro` re-export is a future
  incompatibility (`E0365`) reported on every build; `1.0.3` drops it. `StackSafe`
  and the `#[stacksafe]` attribute keep the same API, and the layout tests that
  exercise the recursion guards pass.

Upstream status: none of these patches are submitted to
`zed-industries/zed`. The layer-shell window kind, glass regions,
`keep_alive` policy and the Clarion-specific window roles are product
requirements of this desktop and stay a downstream fork. The `app_id`
ordering fix and the `debug_bounds` reset are small general bug fixes and
remain candidates for an upstream PR.

The fixed-size launcher uses no edge anchors, Overlay, exclusive zone -1,
and exclusive keyboard focus. Blur is still owned by the Flutter Shell.
There is no silent xdg fallback when layer-shell is unavailable.

`LayerShellOptions.keep_alive` defaults to `false`, preserving GPUI's existing
quit-on-last-window-close behavior. Successfully opening a layer window with
`keep_alive: true` opts the Wayland client into a sticky lifetime policy: it keeps
processing its foreground executor and Wayland events while no windows exist,
so IPC can open a fresh layer surface in the same process. The application must
call `App::quit` for explicit shutdown. Failed window creation does not enable
the policy. This option is application lifetime behavior and sends no protocol
request; it does not keep any hidden window or layer surface mapped.

The plan initially proposed all-edge anchors. Native testing found that Clarion's
Smithay layer arrangement stretches opposite anchors to the entire output even
with a nonzero requested size. No anchors preserves a centered fixed-size panel
without modifying the compositor's existing Shell arrangement.

The Phase 0 gate passed, and the production Apps daemon uses this patch. See
`../../docs/launcher-phase0.md` for the surface/IME feasibility evidence and
`../../docs/launcher-apps.md` for production integration, runtime acceptance and
remaining hardware checks.
