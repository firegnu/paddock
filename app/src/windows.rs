//! paddock's windows: the main one, and at most one Settings and one About window beside it.
//! Opening one that is already open brings it to the front. Quitting, or closing the main window,
//! first puts a value still being typed in Settings into effect.
use crate::{
    about::AboutView,
    fonts::UiFont,
    new_agent::Place,
    settings_view::{SettingsEvent, SettingsView},
    window::{PaddockWindow, traffic_lights},
};
use gpui::{
    App, AppContext as _, Bounds, Entity, Focusable, Global, Render, TitlebarOptions, Window,
    WindowBounds, WindowHandle, WindowOptions, px, size,
};
use objc2::MainThreadOnly as _;
use objc2_app_kit::NSApplication;

#[derive(Default)]
struct Windows {
    main: Option<WindowHandle<PaddockWindow>>,
    settings: Option<WindowHandle<SettingsView>>,
    about: Option<WindowHandle<AboutView>>,
    /// A quit is waiting on Settings' answer.
    quitting: bool,
}

impl Global for Windows {}

/// Remembers the main window; closing it quits, after the same questions as ⌘Q.
pub fn set_main(handle: WindowHandle<PaddockWindow>, cx: &mut App) {
    cx.default_global::<Windows>().main = Some(handle);
    let _ = handle.update(cx, |_, window, cx| {
        window.on_window_should_close(cx, |_, cx| {
            quit(cx);
            false
        })
    });
}

/// The main window, once it is open.
pub(crate) fn main(cx: &App) -> Option<WindowHandle<PaddockWindow>> {
    cx.try_global::<Windows>()?.main
}

/// Brings paddock to the front with `window` first, also when paddock is hidden or the window in
/// the Dock.
pub(crate) fn bring_forward(window: &Window, cx: &App) {
    let Some(native) = crate::window::native_window(window) else {
        return;
    };
    // Outside GPUI's turn: AppKit calls the window back as it changes.
    cx.spawn(async move |cx| {
        let app = NSApplication::sharedApplication(native.mtm());
        if app.isHidden() {
            app.unhide(None);
        }
        if native.isMiniaturized() {
            native.deminiaturize(None);
        }
        cx.update(|cx| cx.activate(true));
        native.makeKeyAndOrderFront(None);
    })
    .detach();
}

/// Brings `handle`'s window to the front; false when it is gone.
fn raise<V: 'static>(handle: Option<WindowHandle<V>>, cx: &mut App) -> bool {
    handle.is_some_and(|handle| {
        handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    })
}

/// A window's own title bar row, `base` points tall at the base interface size: it grows with
/// larger interface sizes, never shrinks below `base`.
pub fn title_bar(base: f32, ui: &UiFont) -> f32 {
    base.max(ui.scale(base))
}

/// A window whose content runs up under a transparent title bar, the traffic lights centred on
/// the view's own top row `title_bar` points tall; AppKit still drags the window from the top.
fn options(
    title: &'static str,
    width: f32,
    height: f32,
    resizable: bool,
    title_bar: f32,
    cx: &App,
) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(width), px(height)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            traffic_light_position: Some(traffic_lights(title_bar)),
        }),
        is_resizable: resizable,
        is_minimizable: resizable,
        window_min_size: Some(size(px(width * 0.75), px(height * 0.75))),
        ..Default::default()
    }
}

/// Opens a window showing `make`'s view and focuses it.
fn open<V: Render + Focusable>(
    options: WindowOptions,
    make: impl FnOnce(&mut Window, &mut gpui::Context<V>) -> V + 'static,
    cx: &mut App,
) -> Option<(WindowHandle<V>, Entity<V>)> {
    let mut made = None;
    let handle = cx
        .open_window(options, |window, cx| {
            announce(window);
            let view = cx.new(|cx| make(window, cx));
            let focus = view.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
            made = Some(view.clone());
            view
        })
        .ok()?;
    Some((handle, made?))
}

pub fn open_settings(cx: &mut App) {
    let windows = cx.default_global::<Windows>();
    let (existing, main) = (windows.settings, windows.main);
    if raise(existing, cx) {
        return;
    }
    let Some(main) = main else { return };
    let Ok(theme) = main.read(cx).map(PaddockWindow::theme) else {
        return;
    };
    let bar = title_bar(crate::settings_view::TITLE_BAR, &UiFont::get(cx));
    let options = options("Settings", 960.0, 720.0, true, bar, cx);
    let Some((handle, settings)) = open(
        options,
        |window, cx| {
            let view = SettingsView::new(theme, crate::config::default_path(), window, cx);
            let this = cx.entity().downgrade();
            window.on_window_should_close(cx, move |_, cx| {
                let _ = this.update(cx, |view, cx| view.finish(cx));
                true
            });
            view
        },
        cx,
    ) else {
        return;
    };
    // The main window takes up what Settings saves, and how a slider shows the ground meanwhile.
    let _ = main.update(cx, |_, _, cx| {
        cx.subscribe(&settings, |main, _, event: &SettingsEvent, cx| {
            let config = match event {
                SettingsEvent::Saved { config, .. } => config,
                SettingsEvent::Preview(translucency) => {
                    return main.preview_translucency(*translucency, cx);
                }
            };
            let mut config = config.clone();
            config.sidebar_width =
                crate::sidebar::fit_width(config.sidebar_width, &UiFont::from_config(&config));
            main.apply(&config, cx);
        })
        .detach()
    });
    cx.default_global::<Windows>().settings = Some(handle);
}

/// The New Agent panel over the main window, set to open the agent at `place` (see
/// [`PaddockWindow::open_new_agent`]).
pub fn open_new_agent(place: Place, cx: &mut App) {
    if let Some(main) = cx.default_global::<Windows>().main {
        let _ = main.update(cx, |main, window, cx| {
            main.open_new_agent(place, window, cx)
        });
    }
}

/// A quit is waiting on its questions.
pub fn quitting(cx: &App) -> bool {
    cx.try_global::<Windows>()
        .is_some_and(|windows| windows.quitting)
}

/// The Settings window, at `page`.
pub fn open_settings_at(page: crate::settings::Page, cx: &mut App) {
    open_settings(cx);
    if let Some(settings) = cx.default_global::<Windows>().settings {
        let _ = settings.update(cx, |view, _, cx| view.show_page(page, cx));
    }
}

/// How a machine stands in the main window, for Settings › Machines (P5-123).
#[derive(Clone, Debug, PartialEq)]
pub enum Standing {
    /// It answers: how many agents its corral holds.
    Online(usize),
    /// Connecting, or waiting to try again: the switcher's words.
    Waiting(String),
    /// Something to fix: the switcher's words.
    Down(String),
    Hidden,
    /// Shown in config.toml but not in the window: written there by hand since paddock started.
    AfterRestart,
}

/// How machine `name` stands in the main window.
pub fn machine_standing(name: &str, cx: &App) -> Standing {
    cx.try_global::<Windows>()
        .and_then(|windows| windows.main)
        .and_then(|main| main.read(cx).ok())
        .and_then(|main| main.machine_standing(name, cx))
        .unwrap_or(Standing::AfterRestart)
}

/// `edit` made to machine `name` (P5-123): written over config.toml as it is now, keeping all
/// else, then put into effect at once in the main window, and in Settings' copy of the file. Call
/// it outside any window's update (`App::defer`). Why not, for the caller to say; nothing was
/// written then.
pub fn edit_machine(
    name: &str,
    edit: &crate::settings::MachineEdit,
    cx: &mut App,
) -> Result<(), String> {
    let path = crate::config::default_path();
    let not = |error: String| format!("Not changed: {error}");
    let disk = crate::settings_view::read(&path).map_err(|error| not(error.to_string()))?;
    let (text, config) = crate::settings::edit_machine(disk.as_deref(), name, edit)
        .map_err(|error| not(format!("{error:#}")))?;
    crate::settings_view::write(&path, &text).map_err(|error| not(error.to_string()))?;
    let windows = cx.default_global::<Windows>();
    let (main, settings) = (windows.main, windows.settings);
    if let Some(main) = main {
        let _ = main.update(cx, |main, window, cx| {
            main.machine_edited(name, edit, &config, window, cx)
        });
    }
    if let Some(settings) = settings {
        let _ = settings.update(cx, |view, _, cx| view.machines_written(text, cx));
    }
    Ok(())
}

/// Settings › Machines with machine `name`'s name as a field, from its capsule's Rename….
pub fn rename_machine(name: &str, cx: &mut App) {
    open_settings_at(crate::settings::Page::Machines, cx);
    if let Some(settings) = cx.default_global::<Windows>().settings {
        let _ = settings.update(cx, |view, window, cx| view.rename_machine(name, window, cx));
    }
}

/// Settings › Machines asking whether to remove machine `name`, from its capsule's Remove….
pub fn remove_machine(name: &str, cx: &mut App) {
    open_settings_at(crate::settings::Page::Machines, cx);
    if let Some(settings) = cx.default_global::<Windows>().settings {
        let _ = settings.update(cx, |view, _, cx| view.ask_remove_machine(name, cx));
    }
}

/// What Diagnostics shows from the main window.
pub fn report(cx: &App) -> Option<crate::diagnostics::Report> {
    let main = cx.try_global::<Windows>()?.main?;
    main.read(cx).ok().map(|main| main.report(cx))
}

pub fn open_about(cx: &mut App) {
    let windows = cx.default_global::<Windows>();
    let (existing, main) = (windows.about, windows.main);
    if raise(existing, cx) {
        return;
    }
    let Some(theme) = main.and_then(|main| main.read(cx).ok().map(PaddockWindow::theme)) else {
        return;
    };
    let ui = UiFont::get(cx);
    let bar = title_bar(crate::about::TITLE_BAR, &ui);
    let options = options(
        "About paddock",
        ui.scale(400.0),
        ui.scale(350.0),
        false,
        bar,
        cx,
    );
    let handle = open(options, |_, cx| AboutView::new(theme, cx), cx);
    cx.default_global::<Windows>().about = handle.map(|(handle, _)| handle);
}

/// Called by `on_app_quit`, before GPUI clears windows, for every way the app can quit.
pub fn shutdown_panes(cx: &mut App) {
    let mut sessions = Vec::new();
    for handle in cx.windows() {
        if let Some(handle) = handle.downcast::<PaddockWindow>()
            && let Ok(panes) = handle.update(cx, |view, _, cx| view.take_sessions_for_quit(cx))
        {
            sessions.extend(panes);
        }
    }
    crate::pty::shutdown(sessions);
}

/// Quits, once a value still being typed in Settings is in effect and live shells may end; Cancel
/// keeps paddock running.
pub fn quit(cx: &mut App) {
    let windows = cx.default_global::<Windows>();
    if windows.quitting {
        return;
    }
    windows.quitting = true;
    let (settings, main) = (windows.settings, windows.main);
    cx.spawn(async move |cx| {
        let mut go = true;
        if let Some(settings) = settings {
            let _ = settings.update(cx, |view, _, cx| view.finish(cx));
        }
        if let Some(main) = main
            && let Ok(answer) = main.update(cx, |view, window, cx| {
                window.activate_window();
                view.confirm_quit(window, cx)
            })
        {
            go = answer.await;
        }
        cx.update(|cx| {
            if go {
                if let Some(main) = main {
                    let _ = main.update(cx, |view, _, cx| view.save_layout(cx));
                }
                cx.quit();
            } else {
                cx.default_global::<Windows>().quitting = false;
            }
        });
    })
    .detach();
}

/// How often the screen `window` is on refreshes in a second at the most; 60 if it does not say.
pub fn refreshes(window: &Window) -> f64 {
    use objc2::{msg_send, runtime::AnyObject};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let most = match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::AppKit(appkit)) => {
            let view = appkit.ns_view.as_ptr().cast::<AnyObject>();
            // SAFETY: GPUI hands out its live NSView; the rest are plain getters, the window's
            // screen none while it is on no screen.
            unsafe {
                let ns_window: *mut AnyObject = msg_send![view, window];
                let screen: *mut AnyObject = msg_send![ns_window, screen];
                if screen.is_null() {
                    0
                } else {
                    let most: isize = msg_send![screen, maximumFramesPerSecond];
                    most
                }
            }
        }
        _ => 0,
    };
    if most > 0 { most as f64 } else { 60.0 }
}

/// With `GPUI_TERM_WINDOW_ID` set, prints the macOS window number (`screencapture -l N`) so test
/// screenshots never include other windows on the screen.
pub fn announce(window: &Window) {
    use objc2::{msg_send, runtime::AnyObject};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if std::env::var_os("GPUI_TERM_WINDOW_ID").is_none() {
        return;
    }
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    if let RawWindowHandle::AppKit(appkit) = handle.as_raw() {
        let view = appkit.ns_view.as_ptr().cast::<AnyObject>();
        // SAFETY: GPUI hands out its live NSView; `window` and `windowNumber` are plain getters.
        let number: isize = unsafe {
            let ns_window: *mut AnyObject = msg_send![view, window];
            msg_send![ns_window, windowNumber]
        };
        eprintln!("window-id: {number}");
    }
}
