//! paddock's icon in the menu bar and the panel under it (DESIGN §13 P5-217). GPUI has no menu bar
//! icon, so the icon is AppKit's `NSStatusItem`; the panel is one of GPUI's pop-ups, a panel that
//! takes the keyboard without bringing paddock to the front. The main window has the agents: it
//! says what the icon shows as they are read and what the panel lists, and goes where the panel
//! leads. What is shown, and where, is `menubar.rs`'s; the drawing `menubar_view.rs`'s.
use crate::{
    config::Config,
    icon,
    menubar::{self, Icon, Place, Rect, Screen},
    menubar_view::{Look, PanelEvent, PanelView, WIDTH},
    window::native_window,
    windows,
};
use async_channel::Sender;
use block2::RcBlock;
use gpui::{
    App, AppContext as _, Bounds, DisplayId, Focusable as _, Global, Task, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, point, px, size,
};
use objc2::{
    AnyThread as _, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject},
    sel,
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSAppearanceNameVibrantDark,
    NSAppearanceNameVibrantLight, NSBitmapImageRep, NSCellImagePosition, NSColor,
    NSDeviceRGBColorSpace, NSEvent, NSEventMask, NSFont, NSFontAttributeName, NSFontWeightSemibold,
    NSForegroundColorAttributeName, NSImage, NSScreen, NSStatusBar, NSStatusBarButton,
    NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::{
    NSAppleEventManager, NSArray, NSAttributedString, NSDictionary, NSPoint, NSRect, NSSize,
    NSString, ns_string,
};
use std::{ptr::NonNull, time::Instant};

/// The icon's side, in points.
const SIDE: u32 = 16;

// kCoreEventClass and kAEReopenApplication (Dock or Finder). GPUI's on_reopen skips the event
// while Settings or About is visible, even with the main window put away (P5-220).
const CORE: u32 = u32::from_be_bytes(*b"aevt");
const REOPEN: u32 = u32::from_be_bytes(*b"rapp");

/// What AppKit tells: put on a channel, and taken by GPUI outside AppKit's call.
enum Told {
    /// The icon was pressed.
    Pressed,
    /// That press is over: AppKit has taken the icon's highlight back.
    Released,
    /// A press on something of another application.
    Elsewhere,
    Reopen,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this has no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PaddockMenuBarTarget"]
    #[ivars = Sender<Told>]
    struct Target;

    impl Target {
        #[unsafe(method(pressed:))]
        fn pressed(&self, _sender: Option<&AnyObject>) {
            let _ = self.ivars().try_send(Told::Pressed);
            // SAFETY: `released:` is below and takes one object. Only in the run loop's usual
            // mode, so once AppKit is done following the mouse.
            unsafe {
                let nothing: Option<&AnyObject> = None;
                let _: () = msg_send![
                    self,
                    performSelector: sel!(released:),
                    withObject: nothing,
                    afterDelay: 0.0f64,
                ];
            }
        }

        #[unsafe(method(released:))]
        fn released(&self, _nothing: Option<&AnyObject>) {
            let _ = self.ivars().try_send(Told::Released);
        }

        #[unsafe(method(reopen:withReplyEvent:))]
        fn reopen(&self, _event: &AnyObject, _reply: &AnyObject) {
            let _ = self.ivars().try_send(Told::Reopen);
        }
    }
);

/// The icon in the menu bar, gone from it when dropped.
struct StatusItem {
    item: Retained<NSStatusItem>,
    button: Retained<NSStatusBarButton>,
    /// The button does not keep it.
    target: Retained<Target>,
    main: MainThreadMarker,
}

impl StatusItem {
    fn new(tell: Sender<Told>, main: MainThreadMarker) -> Option<StatusItem> {
        let image = stirrup()?;
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let button = item.button(main)?;
        let target = Target::alloc(main).set_ivars(tell);
        // SAFETY: NSObject's `init`.
        let target: Retained<Target> = unsafe { msg_send![super(target), init] };
        // SAFETY: `pressed:` takes the sender, and the target is kept as long as the button.
        unsafe {
            button.setTarget(Some(&target));
            button.setAction(Some(sel!(pressed:)));
        }
        button.sendActionOn(NSEventMask::LeftMouseDown);
        button.setImage(Some(&image));
        button.setImagePosition(NSCellImagePosition::ImageOnly);
        Some(StatusItem {
            item,
            button,
            target,
            main,
        })
    }

    fn show(&self, icon: &Icon) {
        let count = match icon {
            Icon::Count(count) => Some(count),
            Icon::Plain | Icon::Faded => None,
        };
        self.button.setAppearsDisabled(*icon == Icon::Faded);
        self.button.setImagePosition(match count {
            Some(_) => NSCellImagePosition::ImageLeading,
            None => NSCellImagePosition::ImageOnly,
        });
        let title = count.map(|count| amber(&format!(" {count}")));
        self.button
            .setAttributedTitle(&title.unwrap_or_else(NSAttributedString::new));
    }

    /// Where the panel opens for a press just made; none without a screen.
    fn place(&self, width: f64) -> Option<Place> {
        let screens: Vec<Screen> = NSScreen::screens(self.main)
            .iter()
            .filter_map(|screen| {
                Some(Screen {
                    id: number(&screen)?,
                    frame: rect(screen.frame()),
                    visible: rect(screen.visibleFrame()),
                })
            })
            .collect();
        let press = NSEvent::mouseLocation();
        let bar = NSStatusBar::systemStatusBar().thickness();
        menubar::place(self.frame()?, (press.x, press.y), &screens, bar, width)
    }

    fn frame(&self) -> Option<Rect> {
        Some(rect(self.button.window()?.frame()))
    }

    /// The mouse is over the icon.
    fn under_mouse(&self) -> bool {
        let at = NSEvent::mouseLocation();
        self.frame().is_some_and(|frame| frame.holds((at.x, at.y)))
    }
}

impl Drop for StatusItem {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}

fn rect(rect: NSRect) -> Rect {
    Rect {
        x: rect.origin.x,
        y: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    }
}

/// The display `screen` is, by the number GPUI goes by too.
fn number(screen: &NSScreen) -> Option<u32> {
    let number = screen
        .deviceDescription()
        .objectForKey(ns_string!("NSScreenNumber"))?;
    // SAFETY: AppKit's `NSScreenNumber` is an NSNumber with the display's id.
    Some(unsafe { msg_send![&*number, unsignedIntValue] })
}

/// The stirrup as a template, for the menu bar to colour: at one and at two pixels to the point.
fn stirrup() -> Option<Retained<NSImage>> {
    let points = NSSize::new(SIDE.into(), SIDE.into());
    let image = NSImage::initWithSize(NSImage::alloc(), points);
    for pixels in [SIDE, 2 * SIDE] {
        let side = pixels as isize;
        // SAFETY: without planes AppKit makes room for `side` rows of `side` pixels, four bytes
        // each, as they are filled below.
        let picture = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(),
                std::ptr::null_mut(),
                side,
                side,
                8,
                4,
                true,
                false,
                NSDeviceRGBColorSpace,
                4 * side,
                32,
            )
        }?;
        let bytes = icon::menu_bar(pixels);
        let room = picture.bitmapData();
        if room.is_null() {
            return None;
        }
        // SAFETY: `room` is that many bytes, just made, and nobody else's yet.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), room, bytes.len()) };
        picture.setSize(points);
        image.addRepresentation(&picture);
    }
    image.setTemplate(true);
    image.setAccessibilityDescription(Some(ns_string!("paddock")));
    Some(image)
}

/// `text` in the amber of someone waiting, light on a dark menu bar and dark on a light one, as
/// the menu bar changes.
fn amber(text: &str) -> Retained<NSAttributedString> {
    let srgb = |red: u8, green: u8, blue: u8| {
        let [red, green, blue] = [red, green, blue].map(|part| f64::from(part) / 255.0);
        NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0)
    };
    let (light, dark) = (srgb(0xf0, 0xc6, 0x68), srgb(0x8a, 0x5a, 0x00));
    let pick = RcBlock::new(move |appearance: NonNull<NSAppearance>| {
        // SAFETY: AppKit's constants, and the appearance it asks for, live for this call.
        let on_dark = unsafe {
            let darks = [NSAppearanceNameDarkAqua, NSAppearanceNameVibrantDark];
            let lights = [NSAppearanceNameAqua, NSAppearanceNameVibrantLight];
            let names = NSArray::from_slice(&[darks[0], darks[1], lights[0], lights[1]]);
            let best = appearance
                .as_ref()
                .bestMatchFromAppearancesWithNames(&names);
            best.is_some_and(|best| darks.iter().any(|dark| **dark == *best))
        };
        NonNull::from(if on_dark { &*light } else { &*dark })
    });
    // SAFETY: the block keeps both colours it returns, and AppKit keeps the block.
    let color = unsafe { NSColor::colorWithName_dynamicProvider(None, &pick) };
    // SAFETY: AppKit's constants, each with the kind of value it takes.
    unsafe {
        let font = NSFont::monospacedDigitSystemFontOfSize_weight(13.0, NSFontWeightSemibold);
        let keys = [NSForegroundColorAttributeName, NSFontAttributeName];
        let values: [Retained<AnyObject>; 2] = [color.into(), font.into()];
        let attributes = NSDictionary::from_retained_objects(&keys, &values);
        NSAttributedString::new_with_attributes(&NSString::from_str(text), &attributes)
    }
}

/// Hears presses in other applications while it is kept: a press on another menu bar icon or the
/// desktop need not take the keyboard from the panel.
struct Watch(Retained<AnyObject>);

impl Watch {
    fn new(tell: Sender<Told>) -> Option<Watch> {
        let heard = RcBlock::new(move |_: NonNull<NSEvent>| {
            let _ = tell.try_send(Told::Elsewhere);
        });
        let mask =
            NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
        NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &heard).map(Watch)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the monitor AppKit gave, taken back once.
        unsafe { NSEvent::removeMonitor(&self.0) };
    }
}

/// The panel while it is open.
struct Open {
    window: WindowHandle<PanelView>,
    _watch: Option<Watch>,
}

struct Shown {
    item: StatusItem,
    icon: Icon,
    open: Option<Open>,
    /// When the panel last closed because something else was pressed.
    closed: Option<Instant>,
    tell: Sender<Told>,
    _listening: Task<()>,
}

/// Set once in `main`, and only there: without it, as in tests, there is never an icon.
#[derive(Default)]
struct MenuBar {
    /// A test run: never an icon, whatever Settings says.
    test_run: bool,
    shown: Option<Shown>,
}

impl Global for MenuBar {}

/// Puts the icon in the menu bar if `config` has it.
pub fn install(config: &Config, cx: &mut App) {
    cx.set_global(MenuBar {
        test_run: std::env::var_os("PADDOCK_NO_ACTIVATE").is_some(),
        shown: None,
    });
    apply(config, cx);
}

/// Puts the icon there or takes it away, as Settings has it now.
pub(crate) fn apply(config: &Config, cx: &mut App) {
    let Some(bar) = cx.try_global::<MenuBar>() else {
        return;
    };
    let wanted = menubar::wanted(config.menu_bar_icon, bar.test_run);
    if wanted == bar.shown.is_some() {
        return;
    }
    if !wanted {
        if windows::hidden(cx) {
            watch_reopen(false, cx);
        }
        close(None, cx);
        cx.global_mut::<MenuBar>().shown = None;
        return;
    }
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let (tell, told) = async_channel::unbounded();
    let Some(item) = StatusItem::new(tell.clone(), main) else {
        return;
    };
    let listening = cx.spawn(async move |cx| {
        while let Ok(told) = told.recv().await {
            cx.update(|cx| hear(told, cx));
        }
    });
    cx.global_mut::<MenuBar>().shown = Some(Shown {
        item,
        icon: Icon::Plain,
        open: None,
        closed: None,
        tell,
        _listening: listening,
    });
}

fn shown(cx: &mut App) -> Option<&mut Shown> {
    cx.try_global::<MenuBar>()?;
    cx.global_mut::<MenuBar>().shown.as_mut()
}

/// Whether there is an icon, and whether its panel is open.
pub(crate) fn state(cx: &App) -> Option<bool> {
    let shown = cx.try_global::<MenuBar>()?.shown.as_ref()?;
    shown.item.item.isVisible().then_some(shown.open.is_some())
}

/// Take reopen events only while the main window is put away. The icon's target passes them on
/// just as it passes on a click, outside AppKit's call.
pub(crate) fn watch_reopen(hidden: bool, cx: &mut App) {
    let Some(shown) = shown(cx) else { return };
    let manager = NSAppleEventManager::sharedAppleEventManager();
    // SAFETY: the two event codes are UInt32. The target takes the event and reply descriptors
    // and stays with the icon until the handler is removed.
    unsafe {
        if hidden {
            let _: () = msg_send![
                &*manager,
                setEventHandler: &*shown.item.target,
                andSelector: sel!(reopen:withReplyEvent:),
                forEventClass: CORE,
                andEventID: REOPEN,
            ];
        } else {
            let _: () = msg_send![
                &*manager,
                removeEventHandlerForEventClass: CORE,
                andEventID: REOPEN,
            ];
        }
    }
}

/// Shows `icon`; nothing is done while it stays the same.
pub(crate) fn show(icon: Icon, cx: &mut App) {
    if let Some(shown) = shown(cx).filter(|shown| shown.icon != icon) {
        shown.item.show(&icon);
        shown.icon = icon;
    }
}

/// Fills the open panel with what the agents do now.
pub(crate) fn fill(panel: menubar::Panel, cx: &mut App) {
    let open = shown(cx).and_then(|shown| shown.open.as_ref());
    if let Some(window) = open.map(|open| open.window) {
        let _ = window.update(cx, |view, _, cx| view.fill(panel, cx));
    }
}

fn hear(told: Told, cx: &mut App) {
    let Some(shown) = shown(cx) else {
        return;
    };
    match told {
        Told::Reopen => windows::reopen(cx),
        Told::Pressed if shown.open.is_some() => close(None, cx),
        Told::Pressed if menubar::only_closed(shown.closed.take(), Instant::now()) => {}
        Told::Pressed => open(cx),
        Told::Released => shown.item.button.highlight(shown.open.is_some()),
        // One on the icon is told as such.
        Told::Elsewhere if shown.open.is_none() || shown.item.under_mouse() => {}
        Told::Elsewhere => {
            shown.closed = Some(Instant::now());
            close(None, cx);
        }
    }
}

/// Closes the panel: the one in `window` if it is still that, or whichever is open.
fn close(window: Option<WindowHandle<PanelView>>, cx: &mut App) {
    let Some(shown) = shown(cx) else {
        return;
    };
    let ours = |open: &mut Open| window.is_none_or(|window| window == open.window);
    let Some(open) = shown.open.take_if(ours) else {
        return;
    };
    shown.item.button.highlight(false);
    let _ = open
        .window
        .update(cx, |_, window, _| window.remove_window());
}

fn open(cx: &mut App) {
    let Some(main) = windows::main(cx) else {
        return;
    };
    let Ok(look) = main.update(cx, |main, _, cx| main.menubar_look(cx)) else {
        return;
    };
    let width = crate::fonts::UiFont::get(cx).scale(WIDTH);
    let Some(shown) = shown(cx) else {
        return;
    };
    let Some(place) = shown.item.place(width.into()) else {
        return;
    };
    let watch = Watch::new(shown.tell.clone());
    let Some(window) = open_panel(look, place, width, cx) else {
        return;
    };
    if let Some(shown) = self::shown(cx) {
        shown.item.button.highlight(true);
        shown.open = Some(Open {
            window,
            _watch: watch,
        });
    }
    // Now that the panel is known to be open: the titles of the tasks are read.
    let _ = main.update(cx, |main, _, cx| main.tell_menubar(cx));
}

/// The panel's window at `place`, with the keyboard, paddock staying where it is.
fn open_panel(
    look: Look,
    place: Place,
    width: f32,
    cx: &mut App,
) -> Option<WindowHandle<PanelView>> {
    let most = px(place.most as f32);
    let bounds = Bounds::new(
        point(px(place.left as f32), px(place.top as f32)),
        size(px(width), most),
    );
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id: Some(DisplayId::from(u64::from(place.screen))),
        titlebar: None,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        // Shown once it is as tall as what is in it.
        show: false,
        focus: false,
        ..Default::default()
    };
    let window = cx
        .open_window(options, |window, cx| {
            if let Some(panel) = native_window(window) {
                // Also while paddock is hidden (⌘H) or not in front, when a panel hides by itself.
                panel.setCanHide(false);
                panel.setHidesOnDeactivate(false);
            }
            let view = cx.new(|cx| PanelView::new(look, most, window, cx));
            window.focus(&view.focus_handle(cx), cx);
            view
        })
        .ok()?;
    let view = window.entity(cx).ok()?;
    cx.subscribe(&view, move |_, event: &PanelEvent, cx| match event {
        PanelEvent::Height => fit(window, cx),
        PanelEvent::Close => close(Some(window), cx),
        PanelEvent::Quit => {
            close(Some(window), cx);
            windows::quit(cx);
        }
        PanelEvent::Left => {
            if let Some(shown) = shown(cx).filter(|shown| {
                let open = shown.open.as_ref();
                open.is_some_and(|open| open.window == window)
            }) {
                shown.closed = Some(Instant::now());
            }
            close(Some(window), cx);
        }
        PanelEvent::Go(go) => {
            close(Some(window), cx);
            if let Some(main) = windows::main(cx) {
                let _ = main.update(cx, |main, window, cx| {
                    windows::bring_forward(window, cx).detach();
                    main.open_from_menubar(go, window, cx);
                });
            }
        }
    })
    .detach();
    // The first drawing, done by now, told how tall it is.
    fit(window, cx);
    let _ = window.update(cx, |_, window, _| window.activate_window());
    Some(window)
}

/// Makes the panel as tall as what is in it, its top staying where it is.
fn fit(window: WindowHandle<PanelView>, cx: &mut App) {
    let Ok(Some((panel, height))) = window.update(cx, |view, window, _| {
        Some((native_window(window)?, f64::from(view.height()?)))
    }) else {
        return;
    };
    // Outside GPUI's turn: AppKit calls the window back as it changes.
    cx.spawn(async move |_| {
        let frame = panel.frame();
        if frame.size.height != height {
            let origin = NSPoint::new(frame.origin.x, frame.origin.y + frame.size.height - height);
            let size = NSSize::new(frame.size.width, height);
            panel.setFrame_display(NSRect::new(origin, size), true);
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::class;

    /// What AppKit makes of the icon and the number, without putting them in a menu bar.
    #[test]
    fn the_icon_is_a_template_and_the_number_goes_by_the_menu_bar() {
        let image = stirrup().expect("a picture of the stirrup");
        assert!(image.isTemplate());
        assert_eq!(image.size(), NSSize::new(16.0, 16.0));
        assert_eq!(image.representations().len(), 2);

        let text = amber(" 9+");
        assert_eq!(text.string().to_string(), " 9+");
        // SAFETY: AppKit's constants; the attribute is the colour `amber` gave.
        let red_on = |name| unsafe {
            let color = text
                .attribute_atIndex_effectiveRange(
                    NSForegroundColorAttributeName,
                    0,
                    std::ptr::null_mut(),
                )
                .and_then(|color| color.downcast::<NSColor>().ok())
                .expect("a colour");
            let red = std::cell::Cell::new(0.0);
            let look = NSAppearance::appearanceNamed(name).expect("the system's appearance");
            look.performAsCurrentDrawingAppearance(&RcBlock::new(|| {
                let space: Retained<AnyObject> = msg_send![class!(NSColorSpace), sRGBColorSpace];
                let color: Option<Retained<NSColor>> =
                    msg_send![&*color, colorUsingColorSpace: &*space];
                let color = color.expect("in sRGB");
                red.set((color.redComponent() * 255.0).round());
            }));
            red.get()
        };
        // SAFETY: AppKit's constants.
        let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
        assert_eq!((red_on(light), red_on(dark)), (138.0, 240.0));
    }
}
