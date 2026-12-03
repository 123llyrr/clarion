//! Test-only construction: no GPUI platform, Wayland, D-Bus or command socket.
use super::*;

pub(crate) fn test_host(
    cx: &mut App,
    catalog: AppCatalog,
    environment: HashMap<String, String>,
) -> Entity<Host> {
    let (backend, _events) = backend::Backend::start(backend::Options {
        environment: environment.clone(),
        preview: true,
        command_server: false,
    })
    .unwrap();
    let (events, _receiver) = async_channel::unbounded();
    let service = services::start(events, true);
    let (thumbnail_tx, _thumbnail_rx) = async_channel::unbounded();
    let thumbnail_service = crate::thumbnails::start(thumbnail_tx, true);
    let (desktop_actions, _desktop_events) = async_channel::unbounded();
    cx.new(|_| Host {
        prefs: Preferences::default(),
        desktop: Default::default(),
        system: Default::default(),
        tiling_mode: clarion_ipc::TilingMode::Scrolling,
        power_profile_pending: None,
        power_profile_epoch: 0,
        battery_charge_limit: None,
        battery_charge_epoch: 0,
        catalog: Arc::new(catalog),
        launch_history: Arc::new(Default::default()),
        file_hits: Arc::default(),
        file_query: String::new(),
        file_searching: false,
        file_search_error: None,
        wallpapers: Arc::default(),
        wallpaper_scanning: false,
        current_wallpaper: None,
        bar_band: None,
        bar_band_generation: 0,
        wallpaper_batches: Default::default(),
        notifications: Arc::new(Vec::new()),
        tray: Arc::new(Vec::new()),
        tray_expanded: false,
        history: Arc::new(Vec::new()),
        clipboard_available: false,
        clipboard_paused: false,
        tray_menu: Vec::new(),
        expanded_menus: Vec::new(),
        collapsing_menus: Vec::new(),
        error: None,
        error_generation: 0,
        panel: None,
        panel_output: None,
        anchored: None,
        panel_exit: false,
        preview: true,
        dnd: false,
        folder_drag_layer: false,
        folder_drop_preview: false,
        revision: 0,
        backend,
        file_search_generation: 0,
        service,
        desktop_actions,
        local_preferences: false,
        environment,
        outputs: BTreeMap::new(),
        popup: None,
        menu: None,
        menu_opening: false,
        spotlight_menu: None,
        spotlight_menu_opening: false,
        auth: None,
        auth_window: None,
        auth_return: None,
        thumbnails: Arc::new(HashMap::new()),
        thumbnail_service,
        thumbnail_generation: 0,
        thumbnail_targets: Vec::new(),
        thumbnail_live: false,
        thumbnails_unavailable: false,
        dock_hover_popup: false,
        dock_hover_tile: false,
        dock_recents: Arc::new(Vec::new()),
        dispatch_output: None,
        exiting: None,
        exit_generation: 0,
        toast: None,
        toast_id: None,
        options: Options {
            preview: true,
            demo: false,
            monitor: 0,
            output_name: None,
            quit_after: None,
            check: false,
            no_wallpaper: true,
        },
        ready: false,
        preferences_placed: None,
        last_target: HashMap::new(),
        targets_pending: false,
        auto_hidden: false,
        launches: HashMap::new(),
        dock_folder_cache: HashMap::new(),
        dock_folder_errors: HashMap::new(),
        folder_navigation: None,
        folder_scan_generation: HashMap::new(),
        dock_hover: false,
        dock_apps_cache: Default::default(),
        dock_hover_outputs: HashSet::new(),
        dock_edge_hover: false,
        idle_since: Instant::now(),
        last_tick: Instant::now(),
    })
}

pub(crate) fn open_panel(
    host: &Entity<Host>,
    panel: Panel,
    cx: &mut App,
) -> WindowHandle<ShellView> {
    host.update(cx, |host, cx| host.open(panel, cx));
    host.read(cx).popup.expect("test panel was not created")
}

/// Open a panel the way a rested-on Dock tile does: hover-managed, so the Dock
/// paints its thumbnail preview instead of the click menu.
pub(crate) fn open_hover_panel(
    host: &Entity<Host>,
    panel: Panel,
    cx: &mut App,
) -> WindowHandle<ShellView> {
    host.update(cx, |host, cx| {
        host.dock_hover_popup = matches!(panel, Panel::Dock(_));
        host.open(panel, cx)
    });
    host.read(cx)
        .popup
        .expect("test hover panel was not created")
}

pub(crate) fn open_folder(
    host: &Entity<Host>,
    root: std::path::PathBuf,
    cx: &mut App,
) -> WindowHandle<ShellView> {
    host.update(cx, |host, cx| host.apply(Action::OpenFolder(root), cx));
    host.read(cx)
        .popup
        .expect("test folder panel was not created")
}

pub(crate) fn popup(host: &Entity<Host>, cx: &App) -> WindowHandle<ShellView> {
    host.read(cx).popup.expect("test panel was not created")
}

pub(crate) fn snapshot(host: &Entity<Host>, cx: &App) -> Arc<ViewState> {
    Arc::new(host.read(cx).snapshot())
}

pub(crate) fn output_name(host: &Entity<Host>, cx: &App) -> String {
    host.read(cx)
        .outputs
        .keys()
        .next()
        .cloned()
        .expect("test output was not created")
}

/// Register an extra monitor that shares the test platform's only display, so
/// a dispatched action can name an output other than the one that holds focus.
pub(crate) fn register_output(host: &Entity<Host>, name: &str, cx: &mut App) {
    let (width, height) = host.read_with(cx, |host, _| {
        host.outputs
            .values()
            .next()
            .map_or((1200., 800.), |view| (view.width, view.height))
    });
    register_output_sized(host, name, width, height, cx);
}

/// Register an extra monitor with its own logical size. The test platform has
/// one display, so the shared windows stay on it; only the geometry the host
/// records differs, which is what popup placement reads.
pub(crate) fn register_output_sized(
    host: &Entity<Host>,
    name: &str,
    width: f32,
    height: f32,
    cx: &mut App,
) {
    host.update(cx, |host, cx| {
        let Some(view) = host.outputs.values().next() else {
            return;
        };
        let view = OutputViews {
            bar: view.bar,
            dock: view.dock,
            edge: view.edge,
            desktop: view.desktop,
            display: view.display,
            width,
            height,
        };
        host.outputs.insert(name.to_owned(), view);
        host.changed(cx);
    });
}

/// Apply an action tagged with the surface output that dispatched it, the way
/// a bar or Dock click does.
pub(crate) fn dispatch_on_output(
    host: &Entity<Host>,
    output: &str,
    action: Action,
    cx: &mut App,
) -> WindowHandle<ShellView> {
    host.update(cx, |host, cx| {
        host.apply(Action::on_output(output, action), cx)
    });
    host.read(cx).popup.expect("test panel was not created")
}

pub(crate) fn open_dock(host: &Entity<Host>, cx: &mut App) -> WindowHandle<ShellView> {
    host.update(cx, |host, cx| host.reconcile_outputs(cx));
    host.read(cx)
        .outputs
        .values()
        .find_map(|output| output.dock)
        .expect("test Dock was not created")
}

/// Replace the live service handle with a test channel so UI tests can assert
/// the polkit commands a dialog emits.
/// Deliver one service event exactly like the worker thread does, so a test
/// can drive the polkit dialog without a session or system bus.
pub(crate) fn service_event(host: &Entity<Host>, event: services::Event, cx: &mut App) {
    host.update(cx, |host, cx| host.service_event(event, cx));
}

pub(crate) fn auth_window(host: &Entity<Host>, cx: &App) -> WindowHandle<ShellView> {
    host.read(cx)
        .auth_window
        .expect("the auth dialog was not created")
}

pub(crate) fn capture_backend(
    host: &Entity<Host>,
    cx: &mut App,
) -> std::sync::mpsc::Receiver<backend::Command> {
    let (backend, received) = backend::Backend::test_channel(32);
    host.update(cx, |host, _| host.backend = backend);
    received
}

pub(crate) fn capture_service(
    host: &Entity<Host>,
    cx: &mut App,
) -> async_channel::Receiver<services::Command> {
    let (service, received) = services::ServiceHandle::test_channel(32);
    host.update(cx, |host, _| host.service = service);
    received
}

pub(crate) fn age_launch(host: &Entity<Host>, id: &str, elapsed: Duration, cx: &mut App) {
    host.update(cx, |host, cx| {
        *host
            .launches
            .get_mut(id)
            .expect("test application was not launched") = Instant::now() - elapsed;
        host.changed(cx);
    });
}

pub(crate) fn set_dock_revealed(host: &Entity<Host>, revealed: bool, cx: &mut App) {
    host.update(cx, |host, cx| {
        host.auto_hidden = !revealed;
        host.reconcile_docks(cx);
        host.changed(cx);
    });
}
