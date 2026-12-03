//! Preference semantics and installed asset lookup without a real desktop.
use std::collections::HashMap;

use gpui::{px, size, TestAppContext};

use super::{
    append_recent_dock_apps, dock_icon_name, dock_icon_roots, output_dimensions, resolve_dock_icon,
    testing, Action, AppCatalog, AppCategory,
};

struct Fixture {
    _root: tempfile::TempDir,
    catalog: AppCatalog,
    environment: HashMap<String, String>,
    original_icon: std::path::PathBuf,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        std::fs::create_dir_all(data.join("applications")).unwrap();
        let original_icon = root.path().join("original.svg");
        std::fs::write(&original_icon, "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\"><rect width=\"64\" height=\"64\" fill=\"red\"/></svg>").unwrap();
        for id in ["alpha", "beta", "gamma", "delta", "epsilon", "zeta"] {
            std::fs::write(data.join("applications").join(format!("{id}.desktop")), format!("[Desktop Entry]\nType=Application\nDBusActivatable=true\nName={id}\nCategories=Utility;\nIcon={}\n", original_icon.display())).unwrap();
        }
        let environment = [
            ("HOME".into(), root.path().to_string_lossy().into_owned()),
            ("XDG_DATA_HOME".into(), data.to_string_lossy().into_owned()),
            (
                "XDG_DATA_DIRS".into(),
                root.path()
                    .join("empty-system")
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "XDG_CONFIG_HOME".into(),
                root.path().join("config").to_string_lossy().into_owned(),
            ),
            (
                "XDG_CONFIG_DIRS".into(),
                root.path()
                    .join("empty-config")
                    .to_string_lossy()
                    .into_owned(),
            ),
            (
                "XDG_CACHE_HOME".into(),
                root.path().join("cache").to_string_lossy().into_owned(),
            ),
            ("XDG_CURRENT_DESKTOP".into(), "clarion".into()),
            ("GTK_ICON_THEME".into(), "PrivateTestTheme".into()),
        ]
        .into();
        let catalog = AppCatalog::load(&environment).unwrap();
        assert_eq!(catalog.apps().len(), 6);
        Self {
            _root: root,
            catalog,
            environment,
            original_icon,
        }
    }
}

#[test]
fn recent_dock_apps_skip_pins_running_duplicates_and_uninstalled_before_applying_the_limit() {
    let fixture = Fixture::new();
    let before = vec!["alpha.desktop".to_owned(), "beta.desktop".to_owned()];
    let recent = [
        "missing.desktop",
        "alpha.desktop",
        "beta.desktop",
        "gamma.desktop",
        "gamma.desktop",
        "delta.desktop",
        "epsilon.desktop",
        "zeta.desktop",
    ]
    .map(str::to_owned);
    let mut ids = before.clone();
    append_recent_dock_apps(&mut ids, &recent, &fixture.catalog, true);
    assert_eq!(
        ids,
        [
            "alpha.desktop",
            "beta.desktop",
            "gamma.desktop",
            "delta.desktop",
            "epsilon.desktop"
        ]
    );
    let mut disabled = before.clone();
    append_recent_dock_apps(&mut disabled, &recent, &fixture.catalog, false);
    assert_eq!(disabled, before);
}

#[test]
fn themed_icon_roles_and_install_prefixes_are_resolved_without_directory_scans() {
    assert_eq!(
        dock_icon_name("org.mozilla.firefox.desktop", None),
        "safari.svg"
    );
    assert_eq!(
        dock_icon_name("org.codeberg.dnkl.foot.desktop", None),
        "terminal.svg"
    );
    assert_eq!(dock_icon_name("org.kde.dolphin.desktop", None), "home.svg");
    assert_eq!(
        dock_icon_name("org.gnome.Calendar.desktop", None),
        "calendar.svg"
    );
    assert_eq!(
        dock_icon_name("unknown.desktop", Some(AppCategory::Creativity)),
        "preview.png"
    );
    assert_eq!(
        dock_icon_name("unknown.desktop", Some(AppCategory::Social)),
        "generic-application.svg"
    );
    let root = tempfile::tempdir().unwrap();
    let prefix = root.path().join("release");
    let assets = prefix.join("assets/icons");
    let share = prefix.join("share/clarion-shell/icons");
    std::fs::create_dir_all(&assets).unwrap();
    std::fs::create_dir_all(&share).unwrap();
    std::fs::write(assets.join("terminal.svg"), "private release asset").unwrap();
    std::fs::write(share.join("terminal.svg"), "private system-prefix asset").unwrap();
    let roots = dock_icon_roots(Some(&prefix.join("bin/clarion-shell")));
    assert_eq!(
        resolve_dock_icon("terminal.svg", &roots),
        Some(assets.join("terminal.svg"))
    );
    std::fs::remove_file(assets.join("terminal.svg")).unwrap();
    assert_eq!(
        resolve_dock_icon("terminal.svg", &roots),
        Some(share.join("terminal.svg"))
    );
    assert!(resolve_dock_icon("absent-private-test-icon.svg", &roots).is_none());
}

fn window() -> clarion_ipc::Window {
    clarion_ipc::Window {
        id: 42,
        title: Some("Private fixture".into()),
        app_id: Some("beta".into()),
        pid: None,
        gtk_app_menu: None,
        app_menu: None,
        workspace_id: Some(7),
        is_focused: true,
        is_minimized: false,
        is_floating: false,
        is_urgent: false,
        focus_timestamp: None,
        layout: clarion_ipc::WindowLayout {
            pos_in_scrolling_layout: None,
            tile_size: (600., 400.),
            window_size: (600, 400),
            tile_pos_in_workspace_view: None,
            window_offset_in_tile: (0., 0.),
        },
    }
}

#[test]
fn window_app_ids_match_desktop_file_shapes_across_compositors() {
    let mut window = window();
    // A compositor may report a reversed-DNS id, a bare name, or something the
    // desktop file encodes in a nested directory.
    for (app_id, desktop_id) in [
        ("org.gnome.Nautilus", "org.gnome.Nautilus.desktop"),
        ("nautilus", "org.gnome.Nautilus.desktop"),
        ("org.gnome.Nautilus", "nautilus.desktop"),
        ("dolphin", "kde4-dolphin.desktop"),
        ("org.kde.dolphin", "kde4-dolphin.desktop"),
    ] {
        window.app_id = Some(app_id.into());
        assert!(
            super::window_matches_app_id(&window, desktop_id),
            "{app_id} should resolve to {desktop_id}"
        );
    }
    // Distinct applications never collapse into one another.
    window.app_id = Some("org.gnome.Nautilus".into());
    assert!(!super::window_matches_app_id(
        &window,
        "org.gnome.Calculator.desktop"
    ));
    assert!(!super::window_matches_app_id(&window, "dolphin.desktop"));
}

#[test]
fn startup_wm_class_matches_toolkit_specific_app_ids() {
    let mut window = window();
    window.app_id = Some("mihomo-party".into());
    let app = clarion_launcher::catalog::DesktopApp {
        id: "clash-party.desktop".into(),
        name: "Clash Party".into(),
        description: String::new(),
        generic_name: String::new(),
        desktop_file: std::path::PathBuf::from("/usr/share/applications/clash-party.desktop"),
        keywords: Vec::new(),
        categories: Vec::new(),
        category: AppCategory::Other,
        icon_path: None,
        icon_name: None,
        startup_wm_class: Some("mihomo-party".into()),
        mime_types: Vec::new(),
        actions: Vec::new(),
    };
    assert!(
        super::window_matches_app(&window, &app),
        "the desktop entry's StartupWMClass names the running window"
    );
    // The desktop file id alone still does not match that window.
    assert!(!super::window_matches_app_id(&window, &app.id));
}

#[test]
fn unresolved_windows_group_by_application_rather_than_window_id() {
    let mut first = window();
    first.id = 1;
    first.app_id = Some("com.example.Gadget".into());
    let mut second = window();
    second.id = 2;
    second.app_id = Some("com.example.Gadget".into());
    let unrelated = window();
    // Two windows from the same unknown application share one Dock tile...
    assert_eq!(
        super::synthetic_dock_id(&first),
        super::synthetic_dock_id(&second)
    );
    // ...and an unrelated application keeps its own.
    assert_ne!(
        super::synthetic_dock_id(&first),
        super::synthetic_dock_id(&unrelated)
    );
    // A window with no app id falls back to its own id.
    let mut anonymous = window();
    anonymous.app_id = None;
    anonymous.id = 9;
    assert_eq!(super::synthetic_dock_id(&anonymous), "window:9");
}

#[gpui::test]
fn dock_preferences_preserve_running_windows_and_choose_the_requested_icon_source(
    cx: &mut TestAppContext,
) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, _| {
        host.prefs.pinned_app_ids = Some(vec!["alpha.desktop".into()]);
        host.desktop.windows = vec![window()];
        host.prefs.recent_app_ids = [
            "missing.desktop",
            "alpha.desktop",
            "beta.desktop",
            "gamma.desktop",
            "delta.desktop",
            "epsilon.desktop",
            "zeta.desktop",
        ]
        .map(str::to_owned)
        .into();
        let apps = host.dock_apps();
        assert_eq!(
            apps.iter().map(|app| app.id.as_str()).collect::<Vec<_>>(),
            [
                "alpha.desktop",
                "beta.desktop",
                "gamma.desktop",
                "delta.desktop",
                "epsilon.desktop"
            ]
        );
        assert!(apps[0].pinned);
        assert_eq!(apps[1].windows[0].id, 42);
        assert_eq!(apps[0].icon.as_ref(), Some(&fixture.original_icon));
        host.prefs.show_recent_applications = false;
        host.prefs.use_original_icons = false;
        let apps = host.dock_apps();
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[1].windows[0].id, 42);
        let icon = apps[0]
            .icon
            .as_ref()
            .expect("packaged icon must be available");
        assert_eq!(icon.file_name().unwrap(), "generic-application.svg");
        assert!(icon.is_file());
        assert_ne!(icon, &fixture.original_icon);
    });
}

#[gpui::test]
fn disabling_minimize_into_app_clears_an_existing_destination_without_losing_window_actions(
    cx: &mut TestAppContext,
) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, cx| {
        host.prefs.pinned_app_ids = Some(vec!["beta.desktop".into()]);
        host.desktop.windows = vec![window()];
        host.reconcile_outputs(cx);
        let output = host
            .outputs
            .keys()
            .next()
            .expect("test display must exist")
            .clone();
        host.desktop.workspaces = vec![clarion_ipc::Workspace {
            id: 7,
            idx: 1,
            name: None,
            output: Some(output),
            is_urgent: false,
            is_active: true,
            is_focused: true,
            active_window_id: Some(42),
        }];
        host.targets();
        assert!(host.last_target.contains_key(&42));
        host.prefs.minimize_into_app = false;
        host.targets();
        assert!(host.last_target.is_empty());
        assert_eq!(host.dock_apps()[0].windows[0].id, 42);
    });
}

fn prepare_target(host: &mut super::Host, cx: &mut gpui::Context<super::Host>) {
    host.prefs.pinned_app_ids = Some(vec!["beta.desktop".into()]);
    host.desktop.connected = true;
    host.desktop.windows = vec![window()];
    host.reconcile_outputs(cx);
    let output = host.outputs.keys().next().unwrap().clone();
    host.desktop.workspaces = vec![clarion_ipc::Workspace {
        id: 7,
        idx: 1,
        name: None,
        output: Some(output),
        is_urgent: false,
        is_active: true,
        is_focused: true,
        active_window_id: Some(42),
    }];
}

fn next_target(
    received: &std::sync::mpsc::Receiver<super::backend::Command>,
) -> (u64, Option<clarion_ipc::DockTarget>, bool) {
    match received.try_recv().unwrap() {
        super::backend::Command::Action(super::CoreAction::SetMinimizeTarget {
            id,
            target,
            reduce_motion,
        }) => (id, target, reduce_motion),
        command => panic!("Unexpected target command: {command:?}"),
    }
}

#[gpui::test]
fn dock_activation_launches_focuses_and_minimizes(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    let (backend, received) = super::backend::Backend::test_channel(8);
    host.update(cx, |host, _| host.backend = backend);
    let make_window = |id: u64, focused: bool, minimized: bool, timestamp: Option<(u64, u32)>| {
        let mut window = window();
        window.id = id;
        window.is_focused = focused;
        window.is_minimized = minimized;
        window.focus_timestamp =
            timestamp.map(|(secs, nanos)| clarion_ipc::Timestamp { secs, nanos });
        window
    };
    // A focused application minimizes its focused window when clicked again.
    let focused = vec![
        make_window(1, false, false, Some((12, 0))),
        make_window(42, true, false, Some((1, 0))),
    ];
    for windows in [focused.clone(), focused] {
        let app = super::DockApp {
            id: "beta.desktop".into(),
            name: "Private test application".into(),
            icon: None,
            windows,
            pinned: true,
        };
        host.update(cx, |host, cx| host.activate_app(&app, cx));
        cx.run_until_parked();
        match received.try_recv().unwrap() {
            super::backend::Command::Action(super::CoreAction::MinimizeWindow { id }) => {
                assert_eq!(id, Some(42));
            }
            command => panic!("Clicking a focused Dock app did not minimize it: {command:?}"),
        }
        assert!(matches!(
            received.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ));
    }
    for (windows, expected) in [
        (
            // No focused window: the most recently used one regains focus.
            vec![
                make_window(1, false, false, None),
                make_window(2, false, false, Some((5, 999_999_999))),
                make_window(3, false, false, Some((6, 0))),
                make_window(4, false, false, Some((6, 1))),
            ],
            4,
        ),
        (
            // A minimized window still counts as open and is preferred when restored.
            vec![
                make_window(1, false, true, Some((3, 0))),
                make_window(2, false, true, Some((8, 0))),
            ],
            2,
        ),
        (
            // Equal or unavailable timestamps use a stable ID tie-breaker,
            // independently of vector order.
            vec![
                make_window(7, false, false, None),
                make_window(3, false, false, None),
            ],
            3,
        ),
        (
            vec![
                make_window(9, false, false, Some((7, 10))),
                make_window(6, false, false, Some((7, 10))),
            ],
            6,
        ),
    ] {
        let app = super::DockApp {
            id: "beta.desktop".into(),
            name: "Private test application".into(),
            icon: None,
            windows,
            pinned: true,
        };
        host.update(cx, |host, cx| host.activate_app(&app, cx));
        cx.run_until_parked();
        match received.try_recv().unwrap() {
            super::backend::Command::Action(super::CoreAction::FocusWindow { id }) => {
                assert_eq!(id, expected);
            }
            command => panic!("Dock activation did not focus an existing window: {command:?}"),
        }
        assert!(matches!(
            received.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Empty)
        ));
    }
    // With no windows at all, the click launches the application.
    let empty = super::DockApp {
        id: "beta.desktop".into(),
        name: "Private test application".into(),
        icon: None,
        windows: Vec::new(),
        pinned: true,
    };
    host.update(cx, |host, cx| host.activate_app(&empty, cx));
    cx.run_until_parked();
    assert!(matches!(
        received.try_recv().unwrap(),
        super::backend::Command::LaunchDesktop(_)
    ));
}

#[gpui::test]
fn clicking_a_focused_dock_app_minimizes_its_window(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    let (backend, received) = super::backend::Backend::test_channel(8);
    host.update(cx, |host, _| host.backend = backend);
    let mut window = window();
    window.id = 9;
    window.is_focused = true;
    let app = super::DockApp {
        id: "beta.desktop".into(),
        name: "Private test application".into(),
        icon: None,
        windows: vec![window],
        pinned: true,
    };
    host.update(cx, |host, cx| host.activate_app(&app, cx));
    cx.run_until_parked();
    match received.try_recv().unwrap() {
        super::backend::Command::Action(super::CoreAction::MinimizeWindow { id }) => {
            assert_eq!(id, Some(9));
        }
        command => panic!("Clicking a focused Dock app did not minimize it: {command:?}"),
    }
}

#[gpui::test]
fn unchanged_targets_republish_reduced_motion_changes_without_duplicate_commands(
    cx: &mut TestAppContext,
) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, cx| {
        prepare_target(host, cx);
        let (backend, received) = super::backend::Backend::test_channel(8);
        host.backend = backend;
        let mut original = None;
        for enabled in [true, false, true, false] {
            host.prefs.reduce_motion = enabled;
            host.targets();
            let (id, target, reduce_motion) = next_target(&received);
            assert_eq!(id, 42);
            assert_eq!(reduce_motion, enabled);
            let target = target.expect("Visible Dock retains a real destination");
            if let Some(original) = &original {
                assert_eq!(&target, original, "Only the motion policy changed");
            } else {
                original = Some(target);
            }
            host.targets();
            assert!(matches!(
                received.try_recv(),
                Err(std::sync::mpsc::TryRecvError::Empty)
            ));
        }
    });
}

#[gpui::test]
fn a_full_queue_does_not_cache_unsent_target_policy_or_cleanup(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, cx| {
        prepare_target(host, cx);
        // Exercise tick's bounded retry without unrelated first-frame startup.
        host.ready = true;
        let (backend, received) = super::backend::Backend::test_channel(1);
        host.backend = backend;
        for enabled in [true, false] {
            host.prefs.reduce_motion = enabled;
            host.backend
                .send(super::backend::Command::RefreshCatalog)
                .unwrap();
            let cached = host.last_target.clone();
            host.targets();
            assert_eq!(host.last_target, cached);
            assert!(host.targets_pending);
            assert!(matches!(
                received.try_recv().unwrap(),
                super::backend::Command::RefreshCatalog
            ));
            host.tick(cx);
            let (id, target, reduce_motion) = next_target(&received);
            assert_eq!(id, 42);
            assert!(target.is_some());
            assert_eq!(reduce_motion, enabled);
            assert_eq!(host.last_target[&42].1, enabled);
            assert!(!host.targets_pending);
        }
        host.prefs.minimize_into_app = false;
        host.backend
            .send(super::backend::Command::RefreshCatalog)
            .unwrap();
        host.targets();
        assert!(host.last_target.contains_key(&42));
        assert!(host.targets_pending);
        let _ = received.try_recv().unwrap();
        host.tick(cx);
        let (id, target, reduce_motion) = next_target(&received);
        assert_eq!(id, 42);
        assert!(target.is_none());
        assert!(!reduce_motion);
        assert!(host.last_target.is_empty());
        assert!(!host.targets_pending);
    });
}

#[gpui::test]
fn auto_hiding_preserves_core_targets_and_real_transitions_reveal_the_dock(
    cx: &mut TestAppContext,
) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, cx| {
        prepare_target(host, cx);
        host.prefs.dock_auto_hide = true;
        let (backend, received) = super::backend::Backend::test_channel(8);
        host.backend = backend;
        host.targets();
        let (id, target, _) = next_target(&received);
        assert_eq!(id, 42);
        assert!(target.is_some());
        let registered = host.last_target.clone();

        host.auto_hidden = true;
        host.targets();
        assert_eq!(host.last_target, registered);
        assert!(
            matches!(
                received.try_recv(),
                Err(std::sync::mpsc::TryRecvError::Empty)
            ),
            "Hiding must not clear an active warp's destination"
        );

        for minimized in [true, false] {
            host.auto_hidden = true;
            host.idle_since = std::time::Instant::now() - std::time::Duration::from_secs(2);
            let mut snapshot = host.desktop.clone();
            snapshot.windows[0].is_minimized = minimized;
            host.backend_event(super::backend::Event::Desktop(snapshot.clone()), cx);
            assert!(
                !host.auto_hidden,
                "A real minimize/restore reveals the destination"
            );
            assert!(host.idle_since.elapsed() < std::time::Duration::from_millis(850));
            assert_eq!(host.last_target, registered);
            assert!(matches!(
                received.try_recv(),
                Err(std::sync::mpsc::TryRecvError::Empty)
            ));

            // Repeated snapshots are not new transitions and cannot continually
            // reveal the Dock or reset its idle hold.
            host.auto_hidden = true;
            host.backend_event(super::backend::Event::Desktop(snapshot), cx);
            assert!(host.auto_hidden);
        }
    });
}

#[gpui::test]
fn external_preferences_disabling_auto_hide_reveal_the_rebuilt_dock(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, cx| {
        prepare_target(host, cx);
        host.prefs.dock_auto_hide = true;
        host.auto_hidden = true;
        let mut preferences = host.prefs.clone();
        preferences.dock_auto_hide = false;
        host.backend_event(super::backend::Event::Preferences(preferences), cx);
        assert!(!host.prefs.dock_auto_hide);
        assert!(
            !host.auto_hidden,
            "Removing the edge trigger must not leave the Dock hidden"
        );
        let dock = host.outputs.values().next().unwrap().dock.unwrap();
        assert!(
            dock.read(cx).unwrap().state.dock_revealed,
            "The rebuilt Dock receives a visible snapshot"
        );
    });
}

#[gpui::test]
fn launching_from_apps_reveals_an_auto_hidden_dock_for_real_feedback(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, cx| {
        prepare_target(host, cx);
        host.prefs.dock_auto_hide = true;
        host.prefs.animate_opening_applications = true;
        host.prefs.reduce_motion = false;
        host.auto_hidden = true;
        let (backend, received) = super::backend::Backend::test_channel(8);
        host.backend = backend;
        host.apply(super::Action::Launch("beta.desktop".into()), cx);
        assert!(matches!(
            received.try_recv().unwrap(),
            super::backend::Command::LaunchDesktop(_)
        ));
        assert!(!host.auto_hidden);
        assert!(host.launches.contains_key("beta.desktop"));
        let dock = host.outputs.values().next().unwrap().dock.unwrap();
        let state = &dock.read(cx).unwrap().state;
        assert!(state.dock_revealed);
        assert!(state.launches.contains_key("beta.desktop"));
    });
}

#[::core::prelude::v1::test]
fn compositor_logical_size_supersedes_a_stale_toolkit_display_cache_without_double_scaling() {
    let logical = clarion_ipc::LogicalOutput {
        x: 0,
        y: 0,
        width: 1920,
        height: 1200,
        scale: 2.,
        transform: clarion_ipc::Transform::Normal,
    };
    let stale = size(px(947.), px(1056.));
    assert_eq!(output_dimensions(Some(logical), stale), (1920., 1200.));
    assert_eq!(output_dimensions(None, stale), (947., 1056.));
    assert_eq!(
        output_dimensions(
            Some(clarion_ipc::LogicalOutput {
                width: 0,
                ..logical
            }),
            stale
        ),
        (947., 1056.)
    );
}

#[gpui::test]
fn the_saved_order_applies_to_the_pinned_group_only(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, _| {
        host.prefs.pinned_app_ids = Some(vec![
            "alpha.desktop".into(),
            "beta.desktop".into(),
            "gamma.desktop".into(),
        ]);
        // Unknown and duplicate entries in the saved order are ignored; pins
        // missing from it keep their relative order at the end.
        host.prefs.dock_order = Some(vec![
            "gamma.desktop".into(),
            "ghost.desktop".into(),
            "alpha.desktop".into(),
        ]);
        assert_eq!(
            host.pinned(),
            ["gamma.desktop", "alpha.desktop", "beta.desktop"]
        );
        // A running unpinned application stays behind the pinned group.
        let mut running = window();
        running.app_id = Some("delta".into());
        host.desktop.windows = vec![running];
        let apps = host.dock_apps();
        assert_eq!(
            apps.iter().map(|app| app.id.as_str()).collect::<Vec<_>>(),
            [
                "gamma.desktop",
                "alpha.desktop",
                "beta.desktop",
                "delta.desktop"
            ]
        );
        assert!(apps[0].pinned && apps[1].pinned && apps[2].pinned);
        assert!(!apps[3].pinned);
        assert_eq!(apps[3].windows[0].id, 42);
    });
}

#[gpui::test]
fn a_drawer_reorder_rewrites_only_the_overflow_positions(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, _| {
        host.prefs.pinned_app_ids = Some(vec![
            "alpha.desktop".into(),
            "beta.desktop".into(),
            "gamma.desktop".into(),
            "delta.desktop".into(),
            "epsilon.desktop".into(),
            "zeta.desktop".into(),
        ]);
    });
    host.read_with(cx, |host, _| {
        // The pinned group is alpha..zeta; a drawer showing the tail (delta,
        // epsilon, zeta) rewrites only those three positions. alpha..gamma keep
        // their place, and unknown ids never enter the order.
        assert_eq!(
            host.pinned(),
            [
                "alpha.desktop",
                "beta.desktop",
                "gamma.desktop",
                "delta.desktop",
                "epsilon.desktop",
                "zeta.desktop"
            ]
        );
        let order = host.reorder_pinned_subset(&[
            "zeta.desktop".into(),
            "ghost.desktop".into(),
            "delta.desktop".into(),
            "epsilon.desktop".into(),
        ]);
        assert_eq!(
            order,
            [
                "alpha.desktop",
                "beta.desktop",
                "gamma.desktop",
                "zeta.desktop",
                "delta.desktop",
                "epsilon.desktop"
            ]
        );
    });
}

#[gpui::test]
fn dock_order_drops_unknown_ids_and_unpinning_prunes_the_saved_arrangement(
    cx: &mut TestAppContext,
) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, cx| {
        host.prefs.pinned_app_ids = Some(vec!["alpha.desktop".into(), "beta.desktop".into()]);
        host.handle(
            Action::DockOrder(vec![
                "beta.desktop".into(),
                "ghost.desktop".into(),
                "beta.desktop".into(),
                "alpha.desktop".into(),
            ]),
            cx,
        );
    });
    cx.run_until_parked();
    host.read_with(cx, |host, _| {
        assert_eq!(
            host.prefs.dock_order,
            Some(vec!["beta.desktop".to_owned(), "alpha.desktop".to_owned()]),
            "unknown and duplicate ids never reach the saved order"
        );
        assert_eq!(host.pinned(), ["beta.desktop", "alpha.desktop"]);
    });
    host.update(cx, |host, cx| {
        host.handle(Action::PinApp("beta.desktop".into()), cx)
    });
    cx.run_until_parked();
    host.read_with(cx, |host, _| {
        assert_eq!(
            host.prefs.dock_order,
            Some(vec!["alpha.desktop".to_owned()]),
            "an unpinned application leaves the saved arrangement"
        );
        assert_eq!(host.pinned(), ["alpha.desktop"]);
    });
}

#[gpui::test]
fn acting_on_a_dock_menu_item_dismisses_the_menu(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    // One-shot menu actions close the popup so it never lingers after a choice.
    for action in [
        Action::PinApp("beta.desktop".into()),
        Action::Launch("beta.desktop".into()),
    ] {
        host.update(cx, |host, cx| {
            host.panel = Some(super::Panel::Dock("beta.desktop".into()));
            host.handle(action.clone(), cx);
        });
        cx.run_until_parked();
        host.read_with(cx, |host, _| {
            assert!(host.panel.is_none(), "a Dock menu item left the menu open");
        });
    }
}

#[gpui::test]
fn an_idle_prefetch_keeps_its_window_frames_warm(cx: &mut TestAppContext) {
    use crate::thumbnails::Event;

    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, _| {
        host.prefs.pinned_app_ids = Some(vec!["beta.desktop".into()]);
        host.desktop.windows = vec![window()];
    });
    host.update(cx, |host, cx| {
        host.apply(Action::PrefetchDockThumbnails("beta.desktop".into()), cx)
    });
    let generation = host.read_with(cx, |host, _| {
        assert_eq!(host.thumbnail_targets, vec![42]);
        host.thumbnail_generation
    });
    host.update(cx, |host, cx| {
        host.thumbnail_event(
            Event::Frame {
                generation,
                id: 42,
                frame: crate::thumbnails::ThumbnailFrame::solid(2, 2, [255, 0, 0, 255]),
            },
            cx,
        )
    });
    host.read_with(cx, |host, _| assert!(host.thumbnails.contains_key(&42)));

    // The pointer left before the preview opened. The frame stays decoded so
    // the next hover can paint immediately; only a closed window evicts it.
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(1300));
    cx.run_until_parked();
    host.read_with(cx, |host, _| {
        assert!(host.panel.is_none());
        assert_eq!(host.thumbnail_targets, vec![42]);
        assert!(host.thumbnails.contains_key(&42));
    });
}

#[gpui::test]
fn a_dynamic_popup_keeps_the_geometry_of_the_output_that_owns_it(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    let primary = cx.update(|cx| {
        testing::open_dock(&host, cx);
        testing::output_name(&host, cx)
    });
    let secondary = format!("zz-{primary}");
    cx.update(|cx| testing::register_output_sized(&host, &secondary, 1600., 1000., cx));
    host.update(cx, |host, _| {
        host.prefs.pinned_app_ids = Some(vec!["beta.desktop".into()]);
        host.desktop.windows = vec![window()];
    });
    host.update(cx, |host, cx| {
        host.apply(
            Action::DockHover {
                output: secondary.clone(),
                hovered: true,
            },
            cx,
        );
        host.apply(
            Action::HoverDock {
                output: secondary.clone(),
                id: "beta.desktop".into(),
            },
            cx,
        );
    });
    let popup = cx.update(|cx| testing::popup(&host, cx));
    // The test platform stores a resize as the live window bounds without
    // emitting a configure, so read the bounds rather than the cached viewport.
    let window_size = |cx: &mut TestAppContext| {
        cx.update(|cx| {
            popup
                .update(cx, |_, window, _| window.bounds().size)
                .expect("the preview window is alive")
        })
    };
    assert_eq!(window_size(cx), size(px(1600.), px(1000.)));

    // Thumbnail and state events call `changed` while the card is open. That
    // refresh must keep the preview on its own output's coordinate system
    // instead of resizing it to the keyboard-focused monitor.
    host.update(cx, |host, cx| host.changed(cx));
    assert_eq!(
        window_size(cx),
        size(px(1600.), px(1000.)),
        "a state refresh must not resize the popup to the focused output"
    );
}

#[gpui::test]
fn a_hover_preview_lands_on_the_monitor_whose_dock_reported_the_hover(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    let primary = cx.update(|cx| {
        testing::open_dock(&host, cx);
        testing::output_name(&host, cx)
    });
    let secondary = format!("zz-{primary}");
    cx.update(|cx| testing::register_output(&host, &secondary, cx));
    host.update(cx, |host, _| {
        host.prefs.pinned_app_ids = Some(vec!["beta.desktop".into()]);
        host.desktop.windows = vec![window()];
    });
    host.update(cx, |host, cx| {
        host.apply(
            Action::DockHover {
                output: secondary.clone(),
                hovered: true,
            },
            cx,
        );
        host.apply(
            Action::HoverDock {
                output: secondary.clone(),
                id: "beta.desktop".into(),
            },
            cx,
        );
    });
    let opened = cx.update(|cx| {
        testing::popup(&host, cx)
            .read_with(cx, |view, _| view.output().to_owned())
            .expect("the preview window is alive")
    });
    assert_eq!(
        opened, secondary,
        "the preview must follow the Dock that owns the pointer, not the focused output"
    );
    host.read_with(cx, |host, _| {
        assert_eq!(host.panel_output.as_deref(), Some(secondary.as_str()));
        assert!(host.dock_hover_popup);
        assert!(host.dock_hover_tile);
    });
}

#[gpui::test]
fn the_dock_losing_the_pointer_after_opening_keeps_the_preview(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, _| {
        host.prefs.pinned_app_ids = Some(vec!["beta.desktop".into()]);
        host.desktop.windows = vec![window()];
    });
    host.update(cx, |host, cx| {
        host.apply(
            Action::DockHover {
                output: "fixture".into(),
                hovered: true,
            },
            cx,
        );
        host.apply(
            Action::HoverDock {
                output: "fixture".into(),
                id: "beta.desktop".into(),
            },
            cx,
        );
    });
    // The preview surface now covers the Dock, so the Dock reports that the
    // pointer left it. That handoff must not dismiss the preview that just
    // opened underneath the same pointer.
    host.update(cx, |host, cx| {
        host.apply(
            Action::DockHover {
                output: "fixture".into(),
                hovered: false,
            },
            cx,
        )
    });
    host.read_with(cx, |host, _| {
        assert!(host.dock_hover_popup, "the preview stays open");
        assert_eq!(host.panel, Some(super::Panel::Dock("beta.desktop".into())));
    });
}

#[gpui::test]
fn a_system_heartbeat_does_not_repaint_the_dock(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    let window = cx.update(|cx| testing::open_dock(&host, cx));
    let view = window.root(cx).expect("the Dock view is alive");
    cx.run_until_parked();
    let before = view.read_with(cx, |view, _| view.render_count);

    // The clock/battery heartbeat updates the bar and desktop but not the Dock.
    cx.update(|cx| {
        host.update(cx, |host, cx| {
            host.system.clock = "23:59".into();
            host.changed_inner(cx, false);
        })
    });
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.render_count),
        before,
        "a clock-only update must not rebuild the Dock row"
    );

    // A real state change still repaints it.
    cx.update(|cx| host.update(cx, |host, cx| host.changed(cx)));
    cx.run_until_parked();
    assert!(
        view.read_with(cx, |view, _| view.render_count) > before,
        "Dock-relevant changes still repaint the row"
    );
}

#[gpui::test]
fn a_service_event_does_not_repaint_the_dock(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    let window = cx.update(|cx| testing::open_dock(&host, cx));
    let view = window.root(cx).expect("the Dock view is alive");
    cx.run_until_parked();
    let before = view.read_with(cx, |view, _| view.render_count);

    cx.update(|cx| {
        host.update(cx, |host, cx| {
            host.service_event(
                crate::services::Event::History {
                    entries: Vec::new(),
                    paused: false,
                    available: true,
                },
                cx,
            )
        })
    });
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |view, _| view.render_count),
        before,
        "notification, tray and clipboard events do not paint the Dock"
    );

    cx.update(|cx| host.update(cx, |host, cx| host.changed(cx)));
    cx.run_until_parked();
    assert!(
        view.read_with(cx, |view, _| view.render_count) > before,
        "real Dock-relevant changes still repaint it"
    );
}

#[gpui::test]
fn a_bottom_dock_surface_reaches_the_screen_edge(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    let window = cx.update(|cx| testing::open_dock(&host, cx));
    let (width, height) = host.read_with(cx, |host, _| {
        let view = host.outputs.values().next().expect("test output");
        (view.width, view.height)
    });
    let metrics = host.read_with(cx, |host, _| host.dock_metrics(width, height));
    let viewport = window
        .update(cx, |_, window, _| window.viewport_size())
        .expect("the Dock window is alive");
    assert_eq!(
        viewport.height,
        px(metrics.surface_height + crate::app::panels::DOCK_EDGE_GAP),
        "the bottom surface includes the hoverable gap below the tray"
    );
}

#[gpui::test]
fn a_long_tick_gap_refreshes_every_surface(cx: &mut TestAppContext) {
    use std::time::Instant;

    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    let before = host.read_with(cx, |host, _| host.revision);
    host.update(cx, |host, cx| {
        // The event loop was suspended for a while (screen blank, lock or
        // system sleep); the first tick after resuming must repaint every
        // layer surface instead of trusting the state from before the pause.
        host.last_tick = Instant::now() - std::time::Duration::from_secs(5);
        host.tick(cx);
    });
    host.read_with(cx, |host, _| {
        assert!(
            host.revision > before,
            "a resumed shell must refresh its surfaces once"
        );
    });
}

#[gpui::test]
fn dock_hover_tracks_each_output_independently(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, cx| {
        host.apply(
            Action::DockHover {
                output: "left".into(),
                hovered: true,
            },
            cx,
        );
        host.apply(
            Action::DockHover {
                output: "right".into(),
                hovered: true,
            },
            cx,
        );
    });
    host.read_with(cx, |host, _| {
        assert!(host.dock_hover);
        assert!(host.dock_hover_outputs.contains("left"));
        assert!(host.dock_hover_outputs.contains("right"));
    });
    host.update(cx, |host, cx| {
        host.apply(
            Action::DockHover {
                output: "left".into(),
                hovered: false,
            },
            cx,
        )
    });
    host.read_with(cx, |host, _| {
        assert!(host.dock_hover, "the right Dock still owns the pointer");
        assert!(!host.dock_hover_outputs.contains("left"));
    });
    host.update(cx, |host, cx| {
        host.apply(
            Action::DockHover {
                output: "right".into(),
                hovered: false,
            },
            cx,
        )
    });
    host.read_with(cx, |host, _| assert!(!host.dock_hover));
}

#[gpui::test]
fn hover_preview_requires_the_named_output_to_be_hovered(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, cx| {
        host.prefs.pinned_app_ids = Some(vec!["beta.desktop".into()]);
        host.desktop.windows = vec![window()];
        host.apply(
            Action::DockHover {
                output: "left".into(),
                hovered: true,
            },
            cx,
        );
        host.apply(
            Action::HoverDock {
                output: "right".into(),
                id: "beta.desktop".into(),
            },
            cx,
        );
    });
    host.read_with(cx, |host, _| {
        assert!(
            host.panel.is_none(),
            "a hover preview cannot open on an output that does not own the pointer"
        );
    });
}

#[gpui::test]
fn prefetching_dock_thumbnails_does_not_open_the_menu(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, _| {
        host.prefs.pinned_app_ids = Some(vec!["beta.desktop".into()]);
        host.desktop.windows = vec![window()];
    });
    host.update(cx, |host, cx| {
        host.apply(Action::PrefetchDockThumbnails("beta.desktop".into()), cx)
    });
    let generation = host.read_with(cx, |host, _| {
        assert!(host.panel.is_none(), "prefetch must not open a preview");
        assert!(!host.dock_hover_popup);
        assert_eq!(host.thumbnail_targets, vec![42]);
        host.thumbnail_generation
    });

    // Opening the preview after the prefetch switches the same targets to a
    // live stream; the warmed frames are already in the cache.
    host.update(cx, |host, cx| {
        host.apply(
            Action::DockHover {
                output: "fixture".into(),
                hovered: true,
            },
            cx,
        );
        host.apply(
            Action::HoverDock {
                output: "fixture".into(),
                id: "beta.desktop".into(),
            },
            cx,
        )
    });
    host.read_with(cx, |host, _| {
        assert!(host.thumbnail_live);
        assert_eq!(host.thumbnail_targets, vec![42]);
        assert!(host.thumbnail_generation >= generation);
    });
}

#[gpui::test]
fn hovering_a_dock_app_opens_its_window_menu(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, _| {
        host.prefs.pinned_app_ids = Some(vec!["beta.desktop".into()]);
        host.desktop.windows = vec![window()];
    });
    host.update(cx, |host, cx| {
        host.apply(
            Action::DockHover {
                output: "fixture".into(),
                hovered: true,
            },
            cx,
        );
        host.apply(
            Action::HoverDock {
                output: "fixture".into(),
                id: "beta.desktop".into(),
            },
            cx,
        )
    });
    host.read_with(cx, |host, _| {
        assert_eq!(host.panel, Some(super::Panel::Dock("beta.desktop".into())));
        assert!(host.dock_hover_popup);
        assert!(host.dock_hover_tile);
        assert_eq!(host.thumbnail_targets, vec![42]);
    });

    // Moving the pointer off the tile keeps the card up but releases the
    // magnified icon.
    host.update(cx, |host, cx| {
        host.handle(Action::DockPreviewTile(false), cx)
    });
    cx.run_until_parked();
    host.read_with(cx, |host, _| {
        assert!(!host.dock_hover_tile);
        assert!(
            host.panel.is_some(),
            "leaving the tile does not close the preview"
        );
    });
    host.update(cx, |host, cx| {
        host.handle(Action::DockPreviewTile(true), cx)
    });
    cx.run_until_parked();
    host.read_with(cx, |host, _| assert!(host.dock_hover_tile));

    // A right-click on the previewed tile swaps the preview for the click
    // menu instead of closing both: the panel stays, now hover-unmanaged.
    host.update(cx, |host, cx| {
        host.handle(Action::Panel(super::Panel::Dock("beta.desktop".into())), cx)
    });
    cx.run_until_parked();
    host.read_with(cx, |host, _| {
        assert_eq!(host.panel, Some(super::Panel::Dock("beta.desktop".into())));
        assert!(!host.dock_hover_popup);
        assert!(!host.dock_hover_tile);
    });
}

#[gpui::test]
fn minimized_windows_do_not_request_capture(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, _| {
        host.prefs.pinned_app_ids = Some(vec!["beta.desktop".into()]);
        let mut minimized = window();
        minimized.is_minimized = true;
        host.desktop.windows = vec![minimized];
    });
    host.update(cx, |host, cx| host.sync_dock_thumbnails(cx));
    host.read_with(cx, |host, _| {
        assert!(host.thumbnail_targets.is_empty());
    });
    host.update(cx, |host, cx| {
        host.apply(
            Action::DockHover {
                output: "fixture".into(),
                hovered: true,
            },
            cx,
        );
        host.apply(
            Action::HoverDock {
                output: "fixture".into(),
                id: "beta.desktop".into(),
            },
            cx,
        )
    });
    host.read_with(cx, |host, _| {
        assert!(host.thumbnail_targets.is_empty());
        assert!(matches!(host.panel, Some(super::Panel::Dock(_))));
    });
}

#[gpui::test]
fn thumbnail_frames_fill_the_cache_and_stale_frames_are_dropped(cx: &mut TestAppContext) {
    use crate::thumbnails::Event;

    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    host.update(cx, |host, _| {
        host.thumbnail_targets = vec![42];
        host.thumbnail_generation = 7;
    });
    host.update(cx, |host, cx| {
        host.thumbnail_event(
            Event::Frame {
                generation: 7,
                id: 42,
                frame: crate::thumbnails::ThumbnailFrame::solid(2, 2, [255, 0, 0, 255]),
            },
            cx,
        )
    });
    let first = host.read_with(cx, |host, _| {
        host.thumbnails
            .get(&42)
            .expect("the first frame is stored")
            .clone()
    });

    // A late frame from the previous menu generation must not replace it.
    host.update(cx, |host, cx| {
        host.thumbnail_event(
            Event::Frame {
                generation: 6,
                id: 42,
                frame: crate::thumbnails::ThumbnailFrame::solid(2, 2, [0, 0, 255, 255]),
            },
            cx,
        )
    });
    host.read_with(cx, |host, _| {
        assert!(std::sync::Arc::ptr_eq(
            &first,
            host.thumbnails.get(&42).unwrap()
        ));
    });

    // A frame for a window outside the current target set is dropped too.
    host.update(cx, |host, _| host.thumbnail_targets.clear());
    host.update(cx, |host, cx| {
        host.thumbnail_event(
            Event::Frame {
                generation: 7,
                id: 42,
                frame: crate::thumbnails::ThumbnailFrame::solid(2, 2, [0, 255, 0, 255]),
            },
            cx,
        )
    });
    host.read_with(cx, |host, _| {
        assert!(std::sync::Arc::ptr_eq(
            &first,
            host.thumbnails.get(&42).unwrap()
        ));
    });

    host.update(cx, |host, cx| {
        host.thumbnail_event(
            Event::Unavailable {
                reason: "test".into(),
            },
            cx,
        )
    });
    host.update(cx, |host, cx| {
        host.thumbnail_event(Event::Closed { id: 42 }, cx)
    });
    host.read_with(cx, |host, _| {
        assert!(host.thumbnails_unavailable);
        assert!(!host.thumbnails.contains_key(&42));
    });
}

#[test]
fn open_applications_stay_in_the_row_when_the_dock_folds() {
    let mut apps: Vec<super::DockApp> = (0..12)
        .map(|index| super::DockApp {
            id: format!("pinned-{index}.desktop"),
            name: format!("Pinned {index}"),
            icon: None,
            windows: if index >= 9 {
                vec![window()]
            } else {
                Vec::new()
            },
            pinned: true,
        })
        .collect();
    apps.push(super::DockApp {
        id: "recent.desktop".into(),
        name: "Recent".into(),
        icon: None,
        windows: Vec::new(),
        pinned: false,
    });

    let counts = super::dock_app_counts(&apps);
    assert_eq!(counts, (3, 9, 0, 1), "three open and nine closed pins");
    let mut metrics =
        crate::dock_motion::DockMetrics::new(apps.len(), 64., 1.45, true, true, false, 640., 700.);
    metrics.restrict_overflow(counts.0, counts.1, counts.2, counts.3);
    assert!(
        metrics.hidden_apps > 0,
        "the row is too short for every pin"
    );

    let visible: Vec<String> = super::dock_display_apps(&apps, &metrics)
        .iter()
        .map(|app| app.id.clone())
        .collect();
    let hidden = super::dock_hidden_apps(&apps, &metrics);
    assert_eq!(hidden.len(), metrics.hidden_apps);

    for index in 9..12 {
        let id = format!("pinned-{index}.desktop");
        assert!(
            visible.contains(&id),
            "the open application {id} keeps its slot"
        );
        assert!(
            !hidden.contains(&id),
            "the open application {id} never folds"
        );
    }
    assert!(
        hidden.iter().all(|id| id != "pinned-11.desktop"),
        "the open tail of the pinned group stays visible"
    );
    assert!(
        hidden.iter().any(|id| id.starts_with("pinned-")),
        "a closed pinned application is what the drawer holds"
    );
}

#[gpui::test]
fn a_notification_click_brings_the_running_application_back(cx: &mut TestAppContext) {
    let fixture = Fixture::new();
    let host = cx
        .update(|cx| testing::test_host(cx, fixture.catalog.clone(), fixture.environment.clone()));
    let (backend, received) = super::backend::Backend::test_channel(8);
    host.update(cx, |host, _| host.backend = backend);
    host.update(cx, |host, cx| {
        host.desktop.windows = vec![window()];
        host.focus_app_named("beta", cx);
    });
    cx.run_until_parked();
    match received.try_recv().expect("the click focuses a window") {
        super::backend::Command::Action(super::CoreAction::FocusWindow { id }) => {
            assert_eq!(id, 42, "the running window is brought back, not relaunched");
        }
        command => panic!("a notification click did not focus the app: {command:?}"),
    }
}
