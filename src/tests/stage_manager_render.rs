use clarion_config::{Config, Workspace, WorkspaceName};
use smithay::reexports::wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::Layer;
use smithay::reexports::wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::Anchor;
use smithay::utils::{Logical, Physical, Point, Size};

use super::client::{ClientId, LayerConfigureProps};
use super::stage_render::pixels;
use super::Fixture;
use crate::layout::LayoutElement as _;
use crate::render_helpers::RenderTarget;

fn add_window(f: &mut Fixture, client: ClientId, color: [u32; 4]) {
    let window = f.client(client).create_window();
    let surface = window.surface.clone();
    window.commit();
    f.double_roundtrip(client);
    let window = f.client(client).window(&surface);
    let buffer = window.spbm.create_u32_rgba_buffer(
        color[0], color[1], color[2], color[3], &window.qh, (),
    );
    window.surface.attach(Some(&buffer), 0, 0);
    window.set_size(1100, 700);
    window.ack_last_and_commit();
    f.double_roundtrip(client);
}

fn add_desktop_layer(f: &mut Fixture) {
    let client = f.state.clients[0].id;
    let panel = f
        .client(client)
        .create_layer(None, Layer::Background, "test-desktop");
    let surface = panel.surface.clone();
    panel.set_configure_props(LayerConfigureProps {
        anchor: Some(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right),
        exclusive_zone: Some(-1),
        ..Default::default()
    });
    panel.commit();
    f.double_roundtrip(client);
    let panel = f.client(client).layer(&surface);
    panel.attach_new_buffer();
    panel.set_size(1280, 800);
    panel.ack_last_and_commit();
    f.double_roundtrip(client);
    f.clarion_complete_animations();
}

fn setup_many(scale: f64, windows: usize) -> Fixture {
    setup_many_with_stage(scale, windows, true)
}

fn setup_many_with_stage(scale: f64, windows: usize, stage_on: bool) -> Fixture {
    let mut config = Config {
        workspaces: ["first"]
            .into_iter()
            .map(|name| Workspace {
                name: WorkspaceName(name.into()),
                open_on_output: None,
                layout: None,
            })
            .collect(),
        ..Default::default()
    };
    config.hotkey_overlay.skip_at_startup = true;
    config.overview.stage_manager.on = stage_on;
    config.layout.auto_stack_new_windows = false;

    let mut f = Fixture::with_config(config);
    f.init_gles_renderer();
    f.add_output(1, (1280, 800));
    let output = f.clarion_output(1);
    output.change_current_state(None, None, Some(smithay::output::Scale::Fractional(scale)), None);
    f.clarion().output_resized(&output);
    let client = f.add_client();
    for index in 0..windows {
        // Distinct colors per window: red, blue, green, ...
        let color = match index {
            0 => [u32::MAX, 0, 0, u32::MAX],
            1 => [0, 0, u32::MAX, u32::MAX],
            2 => [0, u32::MAX, 0, u32::MAX],
            3 => [u32::MAX, u32::MAX, 0, u32::MAX],
            _ => [u32::MAX, 0, u32::MAX, u32::MAX],
        };
        add_window(&mut f, client, color);
    }
    f.clarion().update_render_elements(None);
    f.double_roundtrip(client);
    f.clarion().update_render_elements(None);
    f.double_roundtrip(client);
    f.clarion().update_render_elements(None);
    f.clarion_complete_animations();
    f
}

fn setup(scale: f64) -> Fixture {
    let mut config = Config {
        workspaces: ["first"]
            .into_iter()
            .map(|name| Workspace {
                name: WorkspaceName(name.into()),
                open_on_output: None,
                layout: None,
            })
            .collect(),
        ..Default::default()
    };
    config.hotkey_overlay.skip_at_startup = true;
    config.overview.stage_manager.on = true;

    let mut f = Fixture::with_config(config);
    f.init_gles_renderer();
    f.add_output(1, (1280, 800));
    let output = f.clarion_output(1);
    output.change_current_state(None, None, Some(smithay::output::Scale::Fractional(scale)), None);
    f.clarion().output_resized(&output);
    let client = f.add_client();
    // Two stages: the newest window owns the stage, the older one waits in the
    // rail.
    add_window(&mut f, client, [0, 0, u32::MAX, u32::MAX]);
    add_window(&mut f, client, [u32::MAX, 0, 0, u32::MAX]);
    f.clarion().update_render_elements(None);
    f.clarion_complete_animations();
    f
}

fn at(image: &[u8], width: usize, point: Point<f64, Logical>, scale: f64) -> [u8; 4] {
    let point = Point::<f64, Physical>::from((point.x * scale, point.y * scale))
        .to_i32_round::<i32>();
    let offset = (point.y as usize * width + point.x as usize) * 4;
    [
        image[offset],
        image[offset + 1],
        image[offset + 2],
        image[offset + 3],
    ]
}

#[test]
fn stage_manager_shows_one_window_at_real_size_and_reveals_the_rail() {
    let scale = 1.;
    let mut f = setup(scale);
    let output = f.clarion_output(1);
    let width = f
        .clarion_output(1)
        .current_mode()
        .unwrap()
        .size
        .w as usize;
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();

    // The focused window is the stage; nothing is scaled or remapped.
    let image = pixels(&mut f, RenderTarget::Output);
    let active_center = {
        let workspace = f
            .clarion()
            .layout
            .monitor_for_output(&output)
            .unwrap()
            .active_workspace_ref();
        let active = workspace.active_window().unwrap().core_id();
        let (tile, pos, _) = workspace
            .tiles_with_render_positions()
            .find(|(tile, _, _)| tile.window().core_id() == active)
            .unwrap();
        pos + tile.tile_size().to_point().downscale(2.)
    };
    let stage = at(&image, width, active_center, scale);
    assert!(stage[0] > 200 && stage[1] < 40 && stage[2] < 40,
        "the focused window owns the stage: {stage:?}");

    // The rail geometry is what the pointer code uses for hit testing.
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    assert!(plan.is_empty(), "a resting pointer keeps the rail closed");

    // Bring the pointer to the left edge: the rail slides out with the parked
    // window's live content.
    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    f.clarion().clock.set_complete_instantly(false);
    assert_eq!(plan.cards.len(), 1, "one parked window waits in the rail");
    let card = plan.cards[0];
    assert!(card.geometry.loc.x >= 0. && card.geometry.loc.x < 60.);
    assert!(
        (card.angle - (-0.62)).abs() < 0.05,
        "cards rest turned into the screen: {}",
        card.angle
    );

    let image = pixels(&mut f, RenderTarget::Output);
    let thumb = at(
        &image,
        width,
        card.geometry.loc + card.geometry.size.to_point().downscale(2.),
        scale,
    );
    assert!(thumb[2] > 200 && thumb[0] < 40,
        "the rail renders the parked window: {thumb:?}");

    // The stage window is untouched by the rail: it still covers the right
    // side, and window hit testing needs no scale mapping.
    let stage_again = at(&image, width, active_center, scale);
    assert_eq!(stage_again, stage);
    let hit = f.clarion().layout.window_under(&output, active_center);
    assert!(hit.is_some(), "the stage window still receives pointer hits");

    // Clicking the card is the rail's job; the card is outside the stage.
    assert_eq!(
        f.clarion()
            .stage_manager_ui
            .card_at(&output, card.geometry.loc + card.geometry.size.to_point().downscale(2.)),
        Some(card.core_id)
    );
}

#[test]
fn collected_windows_leave_the_exposed_desktop_interactive() {
    let mut f = setup(1.);
    let output = f.clarion_output(1);
    add_desktop_layer(&mut f);
    f.clarion().update_render_elements(None);

    let (stage_rect, hidden_rect) = {
        let layout = &f.clarion().layout;
        let monitor = layout.monitor_for_output(&output).unwrap();
        let workspace = monitor.active_workspace_ref();
        let active = workspace.active_window().unwrap();
        let stage = workspace.window_render_rect(&active.window).unwrap();
        let hidden = layout.stage_manager_windows(&output)[0];
        let hidden = workspace.window_render_rect(&hidden.window).unwrap();
        (stage, hidden)
    };

    let size = f.clarion_output(1).current_mode().unwrap().size;
    let mut point = None;
    for y in (0..size.h).step_by(8) {
        for x in (0..size.w).step_by(8) {
            let candidate = Point::from((f64::from(x), f64::from(y)));
            if hidden_rect.contains(candidate)
                && !stage_rect.contains(candidate)
                && x > 80
            {
                point = Some(candidate);
                break;
            }
        }
        if point.is_some() {
            break;
        }
    }
    let point = point.expect("an exposed point inside the collected window's old slot");

    {
        let layout = &f.clarion().layout;
        let monitor = layout.monitor_for_output(&output).unwrap();
        assert!(
            monitor.stage_hidden_at(point),
            "the test point lies in the collected window's old rectangle"
        );
    }
    let under = f.clarion().contents_under(point);
    assert_eq!(under.output.as_ref(), Some(&output));
    assert!(
        under.window.is_none(),
        "a collected window must not receive input"
    );
    assert!(
        under.layer.is_some(),
        "the desktop background layer receives input in the exposed area"
    );
}

#[test]
fn stage_manager_click_puts_the_selected_window_on_stage() {
    let scale = 1.;
    let mut f = setup(scale);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    let before = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .active_workspace_ref()
        .active_window()
        .unwrap()
        .core_id();

    // Reveal the rail so its cards become clickable.
    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    f.clarion().clock.set_complete_instantly(false);
    assert_eq!(plan.cards.len(), 1);
    let card = plan.cards[0];
    assert_ne!(card.core_id, before, "the rail holds the other window");
    let center = card.geometry.loc + card.geometry.size.to_point().downscale(2.);

    assert!(f.clarion().stage_manager_click(&output, center));
    assert!(f.clarion().stage_swap_output.is_some(), "the swap animates");
    // The next frame reconciles the stage collection and finishes the swap.
    f.clarion().update_render_elements(None);
    f.clarion_complete_animations();

    let after = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .active_workspace_ref()
        .active_window()
        .unwrap()
        .core_id();
    assert_eq!(after, card.core_id, "the clicked window takes the stage");

    // Nothing is minimized: the old stage window simply returns to the rail.
    let parked: Vec<_> = f
        .clarion()
        .layout
        .stage_manager_windows(&output)
        .iter()
        .map(|window| window.core_id())
        .collect();
    assert!(parked.contains(&before));
    let before_window = f
        .clarion()
        .layout
        .windows()
        .find_map(|(_, window)| (window.core_id() == before).then(|| window.window.clone()))
        .unwrap();
    assert!(!f.clarion().layout.is_minimized(&before_window));
}

#[test]
fn stage_manager_close_button_closes_the_hovered_card_without_a_swap() {
    let scale = 1.;
    let mut f = setup(scale);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    let client = f.state.clients[0].id;
    let before = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .active_workspace_ref()
        .active_window()
        .unwrap()
        .core_id();

    // Reveal the rail: a resting pointer only shows cards, no badges.
    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    assert_eq!(plan.cards.len(), 1);
    let card = plan.cards[0];
    assert!(
        card.close.is_none(),
        "the close badge only appears while a card is hovered"
    );

    // Hover the card: the badge sits in its top-right quadrant.
    let card_centre = card.geometry.loc + card.geometry.size.to_point().downscale(2.);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, card_centre);
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    let hovered = plan.cards[0];
    let close = hovered.close.expect("hover shows the close badge");
    let badge = close.rect.loc + close.rect.size.to_point().downscale(2.);
    assert!(
        badge.x > card_centre.x && badge.y < card_centre.y,
        "the badge sits at the card's top-right: {badge:?} vs {card_centre:?}"
    );
    // The badge is centred on the card's projected top-right corner, so it
    // hangs over the edge instead of floating inside the thumbnail.
    let tuning = f.clarion().stage_manager_ui.tuning();
    let corner: Point<f64, Logical> = Point::from((
        hovered.geometry.loc.x + hovered.geometry.size.w * hovered.angle.cos(),
        hovered.geometry.loc.y
            + hovered.geometry.size.w * hovered.angle.sin() * tuning.shear,
    ));
    assert!(
        (badge.x - corner.x).abs() < 0.01 && (badge.y - corner.y).abs() < 0.01,
        "the badge centre sits on the projected corner: {badge:?} vs {corner:?}"
    );
    assert!(
        close.rect.overlaps(card.geometry),
        "the badge still overlaps the thumbnail"
    );
    assert!(
        !card.geometry.contains_rect(close.rect),
        "the badge sticks out of the thumbnail"
    );
    assert_eq!(
        f.clarion().stage_manager_ui.close_at(&output, badge),
        Some(card.core_id)
    );

    // The badge is actually composited above the sheared card mesh: its
    // centre draws the white cross, not the card's window content.
    let width = f.clarion_output(1).current_mode().unwrap().size.w as usize;
    let image = pixels(&mut f, RenderTarget::Output);
    let cross = at(&image, width, badge, scale);
    assert!(
        cross[..3].iter().all(|channel| *channel > 170),
        "the close badge paints a white cross: {cross:?}"
    );

    // Clicking the badge closes the window and must not take the stage.
    let surface = f
        .clarion()
        .layout
        .windows()
        .find_map(|(_, window)| {
            (window.core_id() == card.core_id).then(|| window.toplevel().wl_surface().clone())
        })
        .unwrap();
    assert!(f.clarion().stage_manager_click(&output, badge));
    assert!(
        f.clarion().stage_swap_output.is_none(),
        "the close badge never starts a stage swap"
    );
    let after = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .active_workspace_ref()
        .active_window()
        .unwrap()
        .core_id();
    assert_eq!(after, before, "the stage window stays on stage");

    f.double_roundtrip(client);
    let client_surface = f
        .client(client)
        .state
        .windows
        .iter()
        .find(|window| {
            wayland_client::Proxy::id(&window.surface).protocol_id()
                == wayland_server::Resource::id(&surface).protocol_id()
        })
        .map(|window| window.surface.clone())
        .expect("the parked window belongs to the test client");
    assert!(
        f.client(client).window(&client_surface).close_requested,
        "the clicked card's window receives a close request"
    );
    f.clarion().clock.set_complete_instantly(false);
}

#[test]
fn closing_a_parked_card_does_not_flash_a_ghost_close_animation() {
    let scale = 1.;
    let mut f = setup(scale);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    let client = f.state.clients[0].id;

    // Reveal the rail, hover the parked card and close it through the badge.
    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    let card = plan.cards[0];
    let card_centre = card.geometry.loc + card.geometry.size.to_point().downscale(2.);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, card_centre);
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    let close = plan.cards[0].close.expect("hover shows the close badge");
    let badge = close.rect.loc + close.rect.size.to_point().downscale(2.);
    assert!(f.clarion().stage_manager_click(&output, badge));

    // The app actually goes away: destroying the toplevel must not leave a
    // close animation captured from the window's parked, off-stage slot.
    let surface = f
        .clarion()
        .layout
        .windows()
        .find_map(|(_, window)| {
            (window.core_id() == card.core_id).then(|| window.toplevel().wl_surface().clone())
        })
        .unwrap();
    let c = f.client(client);
    let idx = c
        .state
        .windows
        .iter()
        .position(|window| {
            wayland_client::Proxy::id(&window.surface).protocol_id()
                == wayland_server::Resource::id(&surface).protocol_id()
        })
        .unwrap();
    let window = c.state.windows.remove(idx);
    window.xdg_toplevel.destroy();
    window.xdg_surface.destroy();
    window.surface.destroy();
    let client_id = c.id;
    f.double_roundtrip(client_id);

    let monitor = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .expect("the output keeps its monitor");
    assert_eq!(
        monitor.closing_windows().count(),
        0,
        "a parked window closing must not animate at the screen edge"
    );
    assert!(
        !f.clarion()
            .layout
            .windows()
            .any(|(_, window)| window.core_id() == card.core_id),
        "the window is gone from the layout"
    );
    f.clarion().clock.set_complete_instantly(false);
}

#[test]
fn opening_a_window_collects_the_old_stage_into_the_rail() {
    let scale = 1.;
    let mut f = setup(scale);
    let output = f.clarion_output(1);
    let client = f.state.clients[0].id;
    // Settle the layout first: the previous stage rect is recorded per frame.
    f.clarion().update_render_elements(None);
    let (old_active, old_rect) = {
        let workspace = f
            .clarion()
            .layout
            .monitor_for_output(&output)
            .unwrap()
            .active_workspace_ref();
        let active = workspace.active_window().unwrap();
        (
            active.core_id(),
            workspace.window_render_rect(&active.window).unwrap(),
        )
    };

    // The new window takes the stage; the old one should not just vanish.
    add_window(&mut f, client, [0, u32::MAX, 0, u32::MAX]);
    f.clarion().update_render_elements(None);
    f.double_roundtrip(client);
    f.clarion().update_render_elements(None);

    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    let flight = plan
        .cards
        .iter()
        .find(|card| card.core_id == old_active && !card.interactive)
        .expect("the old stage window shrinks into the rail");
    // A little time passes between starting the flight and building the
    // plan, so allow a few percent of the shrink.
    assert!(
        flight.geometry.size.w <= old_rect.size.w + 0.5
            && flight.geometry.size.h <= old_rect.size.h + 0.5,
        "the flight never starts larger than the window: {:?} vs {:?}",
        flight.geometry.size,
        old_rect.size
    );
    assert!(
        flight.geometry.size.w > old_rect.size.w * 0.9,
        "the flight starts at the window's on-screen size: {:?} vs {:?}",
        flight.geometry.size,
        old_rect.size
    );
    assert!(
        (flight.geometry.loc.x - old_rect.loc.x).abs() < 80.
            && (flight.geometry.loc.y - old_rect.loc.y).abs() < 80.,
        "the flight starts near the window's position: {:?} vs {:?}",
        flight.geometry.loc,
        old_rect.loc
    );

    // Halfway through the shrink it is smaller than the window, but still on
    // its way to the rail slot.
    let now = f.clarion().clock.now_unadjusted();
    f.clarion()
        .clock
        .set_unadjusted(now + std::time::Duration::from_millis(170));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    let mid = plan
        .cards
        .iter()
        .find(|card| card.core_id == old_active && !card.interactive)
        .expect("the collect flight is still running");
    assert!(
        mid.geometry.size.w < old_rect.size.w * 0.95,
        "the window shrinks towards the rail: {:?} vs {:?}",
        mid.geometry.size,
        old_rect.size
    );
    assert!(mid.geometry.size.w > 0.);
}

#[test]
fn switching_stage_manager_on_collects_the_visible_windows() {
    let scale = 1.;
    let mut f = setup_many_with_stage(scale, 3, false);
    let output = f.clarion_output(1);
    let (active, visible) = {
        let workspace = f
            .clarion()
            .layout
            .monitor_for_output(&output)
            .unwrap()
            .active_workspace_ref();
        let active = workspace.active_window().unwrap().core_id();
        let windows: Vec<(u64, Size<f64, Logical>)> = workspace
            .windows()
            .filter_map(|window| {
                workspace
                    .window_render_rect(&window.window)
                    .map(|rect| (window.core_id(), rect.size))
            })
            .collect();
        (active, windows)
    };
    assert_eq!(visible.len(), 3);

    assert!(
        f.clarion().layout.toggle_stage_manager(),
        "Stage Manager turns on"
    );
    f.clarion().update_render_elements(None);
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;

    for (id, size) in visible.iter().filter(|(id, _)| *id != active) {
        let flight = plan
            .cards
            .iter()
            .find(|card| card.core_id == *id && !card.interactive)
            .unwrap_or_else(|| panic!("window {id} animates into the rail"));
        assert!(
            (flight.geometry.size.w - size.w).abs() < 1.5
                && (flight.geometry.size.h - size.h).abs() < 1.5,
            "window {id} starts at its visible size: {:?} vs {:?}",
            flight.geometry.size,
            size
        );
    }
    assert!(
        plan.cards
            .iter()
            .filter(|card| !card.interactive)
            .all(|card| card.core_id != active),
        "the window on stage stays on stage"
    );
}

#[test]
fn switching_stage_manager_off_grows_the_windows_back_out_of_the_rail() {
    let scale = 1.;
    let mut f = setup_many(scale, 3);
    let output = f.clarion_output(1);
    f.clarion().update_render_elements(None);
    // Compute the rail plan once so the fully open slots are known.
    f.clarion().scene_for_output(&output);
    let hidden = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .stage_hidden()
        .to_vec();
    assert_eq!(hidden.len(), 2, "two windows wait in the rail");

    assert!(
        !f.clarion().layout.toggle_stage_manager(),
        "Stage Manager turns off"
    );
    f.clarion().update_render_elements(None);

    // The released windows grow out of the rail instead of popping back.
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    let restore: Vec<_> = plan
        .cards
        .iter()
        .filter(|card| !card.interactive && hidden.contains(&card.core_id))
        .collect();
    assert_eq!(restore.len(), 2, "both released windows animate back");
    for card in &restore {
        assert!(
            card.geometry.loc.x < 200.,
            "the flight starts at the left rail: {:?}",
            card.geometry
        );
        assert!(card.alpha > 0.99);
    }
    // They stay hidden while their flight is on screen.
    assert_eq!(
        f.clarion()
            .layout
            .monitor_for_output(&output)
            .unwrap()
            .stage_hidden()
            .len(),
        2,
        "the real windows wait for the animation"
    );

    // Once the flight lands, the ordinary windows reappear.
    let now = f.clarion().clock.now_unadjusted();
    let restore_ms = f.clarion().stage_manager_ui.tuning().restore_ms;
    f.clarion()
        .clock
        .set_unadjusted(now + std::time::Duration::from_millis(restore_ms + 80));
    f.clarion().update_render_elements(None);
    assert!(
        f.clarion()
            .layout
            .monitor_for_output(&output)
            .unwrap()
            .stage_hidden()
            .is_empty(),
        "the windows come back after the animation"
    );
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    assert!(
        plan.cards.iter().all(|card| card.interactive),
        "no release flight is left behind"
    );
}

#[test]
fn stage_manager_lists_every_collected_window_in_the_rail() {
    let scale = 1.;
    let mut f = setup_many(scale, 5);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    let parked = f.clarion().layout.stage_manager_windows(&output).len();
    assert_eq!(parked, 4, "every other window is collected");

    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    f.clarion().clock.set_complete_instantly(false);
    assert_eq!(plan.cards.len(), 4, "the rail lists every collected window");

    let width = f.clarion_output(1).current_mode().unwrap().size.w as usize;
    let image = pixels(&mut f, RenderTarget::Output);
    let mut seen = Vec::new();
    for card in &plan.cards {
        let center = card.geometry.loc + card.geometry.size.to_point().downscale(2.);
        let pixel = at(&image, width, center, scale);
        seen.push((card.core_id, [pixel[0], pixel[1], pixel[2]]));
        assert!(
            pixel[..3].iter().any(|c| *c > 180),
            "card {} renders its window content: {pixel:?}",
            card.core_id
        );
    }
    let mut unique: Vec<_> = seen.iter().map(|(_, color)| *color).collect();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), 4, "each card shows a different window: {seen:?}");
}

#[test]
fn stage_manager_swap_animates_the_outgoing_window_into_the_rail() {
    let scale = 1.;
    let mut f = setup(scale);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    let outgoing = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .active_workspace_ref()
        .active_window()
        .unwrap()
        .core_id();

    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    f.clarion().clock.set_complete_instantly(false);
    let card = plan.cards[0];
    let center = card.geometry.loc + card.geometry.size.to_point().downscale(2.);
    assert!(f.clarion().stage_manager_click(&output, center));
    assert!(f.clarion().stage_swap_output.is_some(), "the flight starts");

    let flight = |f: &mut Fixture, millis: u64| {
        let now = f.clarion().clock.now_unadjusted();
        f.clarion()
            .clock
            .set_unadjusted(now + std::time::Duration::from_millis(millis));
        f.clarion().update_render_elements(None);
        f.clarion()
            .scene_for_output(&output)
            .ui
            .stage_rail
            .cards
            .iter()
            .find(|card| card.core_id == outgoing)
            .map(|card| (card.geometry.size.w, card.geometry.size.h))
    };

    let start = flight(&mut f, 1).expect("the outgoing window flies");
    let middle = flight(&mut f, 110).expect("the outgoing window keeps flying");
    assert!(
        middle.0 < start.0,
        "the outgoing window shrinks: {} -> {}",
        start.0,
        middle.0
    );

    let _ = flight(&mut f, 600);
    assert!(
        f.clarion().stage_swap_output.is_none(),
        "the flight finishes and the outgoing window is shown again"
    );
    let end = f
        .clarion()
        .scene_for_output(&output)
        .ui
        .stage_rail
        .cards;
    assert_eq!(end.len(), 1, "only the collected window remains in the rail");
}

#[test]
fn stage_manager_swap_keeps_the_other_collected_windows_hidden() {
    let scale = 1.;
    let mut f = setup_many(scale, 4);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    f.clarion().clock.set_complete_instantly(false);
    let card = plan.cards[0];
    let center = card.geometry.loc + card.geometry.size.to_point().downscale(2.);
    assert!(f.clarion().stage_manager_click(&output, center));
    f.clarion().update_render_elements(None);

    let hidden: Vec<u64> = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .stage_hidden()
        .to_vec();
    assert_eq!(
        hidden.len(),
        4,
        "during the exchange every window is hidden, including the other collected ones: {hidden:?}"
    );

    f.clarion_complete_animations();
    f.clarion().update_render_elements(None);
    let hidden = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .stage_hidden()
        .len();
    assert_eq!(hidden, 3, "afterwards only the collected windows stay hidden");
}

#[test]
fn an_overflowing_rail_scrolls_and_fades_its_edges() {
    let scale = 1.;
    let mut f = setup_many(scale, 9);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    f.clarion().clock.set_complete_instantly(false);
    assert_eq!(
        f.clarion().layout.stage_manager_windows(&output).len(),
        8,
        "nine windows leave eight in the rail"
    );
    assert!(
        plan.cards.len() < 8,
        "the ring only draws the copies that intersect the viewport"
    );

    // Pick a card near the middle: it stays visible after one scroll step.
    let center = view.h / 2.;
    let middle = plan
        .cards
        .iter()
        .min_by(|a, b| {
            let a = (a.geometry.loc.y + a.geometry.size.h / 2. - center).abs();
            let b = (b.geometry.loc.y + b.geometry.size.h / 2. - center).abs();
            a.total_cmp(&b)
        })
        .copied()
        .unwrap();
    let step = f.clarion().stage_manager_ui.scroll_step(&output);
    assert!(step > 0., "the overflowing rail has a scroll step");

    // Animations off: the step snaps so the geometry is readable immediately.
    f.clarion().stage_manager_ui.update_config(true);
    assert!(
        f.clarion()
            .stage_manager_ui
            .scroll_by(&output, step * 2.),
        "the overflowing rail accepts the scroll"
    );
    f.clarion().update_render_elements(None);
    let scrolled = f.clarion().scene_for_output(&output).ui.stage_rail;
    assert!(
        scrolled.cards.iter().any(|card| card.alpha < 0.99),
        "cards crossing the 70% viewport edge fade out"
    );
    let moved = scrolled
        .cards
        .iter()
        .find(|card| card.core_id == middle.core_id)
        .expect("the middle card is still in the viewport");
    assert!(
        (moved.geometry.loc.y - (middle.geometry.loc.y - step * 2.)).abs() < 0.5,
        "the strip moves by the scroll delta: {} -> {}",
        middle.geometry.loc.y,
        moved.geometry.loc.y
    );

    // One full period comes back to the same ring position, so the wheel
    // wraps instead of stopping at either end.
    let period = middle.geometry.size.h * 8. + 16. * 8.;
    f.clarion()
        .stage_manager_ui
        .scroll_by(&output, period);
    f.clarion().update_render_elements(None);
    let wrapped = f.clarion().scene_for_output(&output).ui.stage_rail;
    let again = wrapped
        .cards
        .iter()
        .find(|card| card.core_id == middle.core_id)
        .expect("the middle card is still in the viewport");
    assert!(
        (again.geometry.loc.y - moved.geometry.loc.y).abs() < 0.5,
        "a full period returns the same position: {} vs {}",
        moved.geometry.loc.y,
        again.geometry.loc.y
    );
}

#[test]
fn hovering_a_card_only_turns_it_partway() {
    let mut f = setup(1.);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    f.clarion().clock.set_complete_instantly(true);
    f.clarion().stage_manager_ui.update_config(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    f.clarion().update_render_elements(None);
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    let card = plan.cards[0];
    let center = card.geometry.loc + card.geometry.size.to_point().downscale(2.);

    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, center);
    f.clarion().update_render_elements(None);
    let hovered = f
        .clarion()
        .scene_for_output(&output)
        .ui
        .stage_rail
        .cards
        .iter()
        .find(|card| card.core_id == plan.cards[0].core_id)
        .copied()
        .unwrap();
    assert!(
        hovered.angle < -0.3 && hovered.angle > -0.45,
        "hover turns the card partway, never flat: {}",
        hovered.angle
    );
    assert!(
        (hovered.angle - (-0.341)).abs() < 0.02,
        "hover keeps the strip's angle as a cue: {}",
        hovered.angle
    );
    f.clarion().clock.set_complete_instantly(false);
}

#[test]
fn the_close_badge_keeps_its_card_hovered_over_the_slot_above() {
    let mut f = setup_many(1., 3);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    f.clarion().clock.set_complete_instantly(true);
    f.clarion().stage_manager_ui.update_config(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    assert_eq!(plan.cards.len(), 2);

    // Hover the lower card so its badge hangs over the card above.
    let lower = plan.cards[1];
    let lower_center = lower.geometry.loc + lower.geometry.size.to_point().downscale(2.);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, lower_center);
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    let lower = plan
        .cards
        .iter()
        .find(|card| card.core_id == lower.core_id)
        .copied()
        .unwrap();
    let close = lower.close.expect("hover shows the close badge");
    let above = plan
        .cards
        .iter()
        .find(|card| card.core_id != lower.core_id && card.interactive)
        .expect("the upper card")
        .geometry;

    // Find the part of the badge that overlaps the upper slot.
    let mut overlap = None;
    for x in 0..=20 {
        for y in 0..=20 {
            let point = Point::from((
                close.rect.loc.x + close.rect.size.w * (f64::from(x) / 20.),
                close.rect.loc.y + close.rect.size.h * (f64::from(y) / 20.),
            ));
            if above.contains(point) {
                overlap = Some(point);
                break;
            }
        }
        if overlap.is_some() {
            break;
        }
    }
    let point = overlap.unwrap_or_else(|| {
        panic!(
            "the badge overhangs the card above: lower={:?} close={:?} above={:?}",
            lower.geometry, close.rect, above
        )
    });
    assert_eq!(
        f.clarion().stage_manager_ui.hovered(&output),
        Some(lower.core_id)
    );
    f.clarion().stage_manager_ui.pointer_moved(&output, point);
    assert_eq!(
        f.clarion().stage_manager_ui.hovered(&output),
        Some(lower.core_id),
        "the close badge keeps its own card hovered over the slot above"
    );
    f.clarion().clock.set_complete_instantly(false);
}

#[test]
fn leaving_a_card_animates_back_instead_of_snapping() {
    let mut f = setup(1.);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    f.clarion().update_render_elements(None);
    let resting = f.clarion().scene_for_output(&output).ui.stage_rail.cards[0];
    let center = resting.geometry.loc + resting.geometry.size.to_point().downscale(2.);
    f.clarion().clock.set_complete_instantly(false);

    // Hover: the card lifts smoothly instead of growing in one frame.
    f.clarion().stage_manager_ui.pointer_moved(&output, center);
    let now = f.clarion().clock.now_unadjusted();
    f.clarion()
        .clock
        .set_unadjusted(now + std::time::Duration::from_millis(70));
    f.clarion().update_render_elements(None);
    let hovered = f
        .clarion()
        .scene_for_output(&output)
        .ui
        .stage_rail
        .cards
        .iter()
        .find(|card| card.core_id == resting.core_id)
        .copied()
        .unwrap();
    assert!(
        hovered.geometry.size.w > resting.geometry.size.w,
        "hover lifts the card: {} vs {}",
        hovered.geometry.size.w,
        resting.geometry.size.w
    );

    // Leave the card but keep the rail open: it must ease back, not snap.
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., 4.)));
    let now = f.clarion().clock.now_unadjusted();
    f.clarion()
        .clock
        .set_unadjusted(now + std::time::Duration::from_millis(40));
    f.clarion().update_render_elements(None);
    let leaving = f
        .clarion()
        .scene_for_output(&output)
        .ui
        .stage_rail
        .cards
        .iter()
        .find(|card| card.core_id == resting.core_id)
        .copied()
        .unwrap();
    assert!(
        leaving.geometry.size.w > resting.geometry.size.w,
        "the leave animation is still returning: {} vs {}",
        leaving.geometry.size.w,
        resting.geometry.size.w
    );
    assert!(
        leaving.angle < hovered.angle && leaving.angle > -0.62,
        "the angle returns gradually: {} after {}",
        leaving.angle,
        hovered.angle
    );
}

#[test]
fn the_previous_rail_lingers_before_retracting_on_another_output() {
    let mut f = setup(1.);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    f.add_output(2, (1280, 800));
    let second = f.clarion_output(2);
    let second_view = f
        .clarion()
        .layout
        .monitor_for_output(&second)
        .unwrap()
        .view_size();

    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    assert!(!plan.is_empty(), "the first rail is out");
    assert!(f.clarion().stage_manager_ui.reveal_amount(&output) > 0.9);

    // Working on the other output schedules the hide but keeps the rail
    // usable for the delay.
    f.clarion().stage_manager_ui.pointer_moved(
        &second,
        Point::from((second_view.w / 2., second_view.h / 2.)),
    );
    f.clarion().scene_for_output(&output);
    assert!(
        f.clarion().stage_manager_ui.reveal_amount(&output) > 0.9,
        "the previous rail lingers during the hide delay"
    );

    // Only after the delay does it retract.
    let now = f.clarion().clock.now_unadjusted();
    let delay = f.clarion().stage_manager_ui.tuning().hide_delay_ms;
    f.clarion()
        .clock
        .set_unadjusted(now + std::time::Duration::from_millis(delay + 10));
    assert!(f.clarion().stage_manager_ui.tick());
    f.clarion().scene_for_output(&output);
    assert!(
        f.clarion().stage_manager_ui.reveal_amount(&output) < 0.1,
        "the rail left behind on the first output retracts after the delay"
    );
    f.clarion().clock.set_complete_instantly(false);
}

#[test]
fn returning_to_the_rail_cancels_the_hide_delay() {
    let mut f = setup(1.);
    let output = f.clarion_output(1);
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    assert!(!plan.is_empty());

    // Leave the rail: it stays open until the delay expires.
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((view.w / 2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    assert!(!plan.is_empty(), "the rail waits for the hide delay");

    // Coming back before the deadline cancels the pending hide.
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let now = f.clarion().clock.now_unadjusted();
    let delay = f.clarion().stage_manager_ui.tuning().hide_delay_ms;
    f.clarion()
        .clock
        .set_unadjusted(now + std::time::Duration::from_millis(delay + 10));
    assert!(
        !f.clarion().stage_manager_ui.tick(),
        "the canceled deadline does not retract the rail"
    );
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    assert!(!plan.is_empty());
    f.clarion().clock.set_complete_instantly(false);
}

#[test]
fn closing_a_rail_card_tweens_the_survivors_towards_the_new_centre() {
    let mut f = setup_many(1., 4);
    let output = f.clarion_output(1);
    let client = f.state.clients[0].id;
    let view = f
        .clarion()
        .layout
        .monitor_for_output(&output)
        .unwrap()
        .view_size();
    f.clarion().update_render_elements(None);

    f.clarion().clock.set_complete_instantly(true);
    f.clarion()
        .stage_manager_ui
        .pointer_moved(&output, Point::from((2., view.h / 2.)));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    assert_eq!(plan.cards.len(), 3, "three windows wait in the rail");
    let before: Vec<(u64, f64)> = plan
        .cards
        .iter()
        .map(|card| (card.core_id, card.geometry.loc.y))
        .collect();
    f.clarion().clock.set_complete_instantly(false);

    // Close the middle card from its application side.
    let doomed = plan.cards[1].core_id;
    let surface = f
        .clarion()
        .layout
        .windows()
        .find_map(|(_, window)| {
            (window.core_id() == doomed)
                .then(|| window.toplevel().wl_surface().clone())
        })
        .unwrap();
    let c = f.client(client);
    let index = c
        .state
        .windows
        .iter()
        .position(|window| {
            wayland_client::Proxy::id(&window.surface).protocol_id()
                == wayland_server::Resource::id(&surface).protocol_id()
        })
        .unwrap();
    let window = c.state.windows.remove(index);
    window.xdg_toplevel.destroy();
    window.xdg_surface.destroy();
    window.surface.destroy();
    let client_id = c.id;
    f.double_roundtrip(client_id);
    f.clarion().update_render_elements(None);

    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    let survivors: Vec<_> = plan
        .cards
        .iter()
        .filter(|card| card.interactive && card.core_id != doomed)
        .collect();
    assert_eq!(survivors.len(), 2);
    for card in &survivors {
        let old = before
            .iter()
            .find(|(id, _)| *id == card.core_id)
            .unwrap()
            .1;
        assert!(
            (card.geometry.loc.y - old).abs() < 2.,
            "the survivors start in their old slots: {} vs {old}",
            card.geometry.loc.y
        );
    }

    let reflow_ms = f.clarion().stage_manager_ui.tuning().reflow_ms;
    let now = f.clarion().clock.now_unadjusted();
    f.clarion().clock.set_unadjusted(
        now + std::time::Duration::from_millis(reflow_ms / 2),
    );
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    let middle: Vec<(u64, f64)> = plan
        .cards
        .iter()
        .filter(|card| card.interactive)
        .map(|card| (card.core_id, card.geometry.loc.y))
        .collect();

    let now = f.clarion().clock.now_unadjusted();
    f.clarion()
        .clock
        .set_unadjusted(now + std::time::Duration::from_millis(reflow_ms));
    let plan = f.clarion().scene_for_output(&output).ui.stage_rail;
    for card in plan.cards.iter().filter(|card| card.interactive) {
        let old = before
            .iter()
            .find(|(id, _)| *id == card.core_id)
            .unwrap()
            .1;
        let mid = middle
            .iter()
            .find(|(id, _)| *id == card.core_id)
            .unwrap()
            .1;
        assert!(
            (mid - old).abs() > 0.5 && (card.geometry.loc.y - mid).abs() > 0.5,
            "card {} passes through the tween before settling: {old} -> {mid} -> {}",
            card.core_id,
            card.geometry.loc.y
        );
        assert!(
            (card.geometry.loc.y - old).abs() > 0.5,
            "the card reaches a new re-centred slot"
        );
    }
}
