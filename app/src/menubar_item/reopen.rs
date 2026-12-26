//! GPUI skips on_reopen while Settings or About is visible. Intercept the Dock/Finder event only
//! while the main window is put away. NSAppleEventManager's remove discards AppKit's handler too,
//! so save and restore the exact entry in this process's Apple Event dispatch table (P5-220).
use super::Told;
use async_channel::Sender;
use std::{cell::RefCell, ffi::c_void};

// CoreServices/AppleEvents.h: kCoreEventClass, kAEReopenApplication. The two descriptors are
// opaque to us. On 64-bit macOS SRefCon is a pointer and OSErr is a signed short.
const CORE: u32 = u32::from_be_bytes(*b"aevt");
const REOPEN: u32 = u32::from_be_bytes(*b"rapp");
type Callback = unsafe extern "C" fn(*const c_void, *mut c_void, *mut c_void) -> i16;
type Entry = (Callback, *mut c_void);

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn AEGetEventHandler(
        class: u32,
        id: u32,
        handler: *mut Option<Callback>,
        context: *mut *mut c_void,
        system: u8,
    ) -> i16;
    fn AEInstallEventHandler(
        class: u32,
        id: u32,
        handler: Callback,
        context: *mut c_void,
        system: u8,
    ) -> i16;
    fn AERemoveEventHandler(class: u32, id: u32, handler: Callback, system: u8) -> i16;
}

fn current() -> Result<Option<Entry>, i16> {
    let mut handler = None;
    let mut context = std::ptr::null_mut();
    // SAFETY: both outputs have the types in AppleEvents.h. Only our process's table.
    match unsafe { AEGetEventHandler(CORE, REOPEN, &mut handler, &mut context, 0) } {
        0 => Ok(handler.map(|handler| (handler, context))),
        -1717 => Ok(None), // errAEHandlerNotFound
        error => Err(error),
    }
}

// AppKit dispatches on the main thread. Own the sender there, so the C callback never borrows a
// pointer into an icon which Settings can drop.
thread_local! {
    static TELL: RefCell<Option<Sender<Told>>> = const { RefCell::new(None) };
}

extern "C" fn reopen(_: *const c_void, _: *mut c_void, _: *mut c_void) -> i16 {
    TELL.with_borrow(|tell| {
        if tell
            .as_ref()
            .is_some_and(|tell| tell.try_send(Told::Reopen).is_ok())
        {
            0
        } else {
            -1708 // errAEEventNotHandled
        }
    })
}

pub(super) struct Watch(Option<Entry>);

impl Watch {
    pub(super) fn new(tell: Sender<Told>) -> Option<Self> {
        let previous = current().ok()?;
        // SAFETY: a static handler that ignores its context. Only one main window.
        if unsafe { AEInstallEventHandler(CORE, REOPEN, reopen, std::ptr::null_mut(), 0) } != 0 {
            return None;
        }
        TELL.set(Some(tell));
        Some(Self(previous))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: restore AppKit's untouched callback and context together on the same thread.
        // If no exact entry was present, remove just ours so wildcard handlers apply again.
        unsafe {
            match self.0 {
                Some((callback, data)) => AEInstallEventHandler(CORE, REOPEN, callback, data, 0),
                None => AERemoveEventHandler(CORE, REOPEN, reopen, 0),
            };
        }
        TELL.set(None);
    }
}

#[test]
fn restoring_the_window_restores_the_original_reopen_handler() {
    unsafe extern "C" fn original(_: *const c_void, _: *mut c_void, _: *mut c_void) -> i16 {
        0
    }
    let previous = current().unwrap();
    let context = std::ptr::dangling_mut();
    // SAFETY: a process-local stand-in for AppKit. It does not dereference its context.
    assert_eq!(
        unsafe { AEInstallEventHandler(CORE, REOPEN, original, context, 0) },
        0
    );
    for _ in 0..2 {
        let (tell, told) = async_channel::unbounded();
        let watch = Watch::new(tell).unwrap();
        let (callback, data) = current().unwrap().unwrap();
        assert!(std::ptr::fn_addr_eq(callback, reopen as Callback));
        // SAFETY: our handler above ignores the event and reply. No event leaves this test.
        assert_eq!(
            unsafe { callback(std::ptr::null(), std::ptr::null_mut(), data) },
            0
        );
        assert!(matches!(told.try_recv(), Ok(Told::Reopen)));
        drop(watch);
        let (callback, data) = current()
            .unwrap()
            .expect("no handler for aevt/rapp after showing the window");
        assert!(std::ptr::fn_addr_eq(callback, original as Callback));
        assert_eq!(data, context);
        assert!(told.is_closed());
    }
    // SAFETY: put back the exact original pair or remove our stand-in.
    unsafe {
        match previous {
            Some((callback, data)) => AEInstallEventHandler(CORE, REOPEN, callback, data, 0),
            None => AERemoveEventHandler(CORE, REOPEN, original, 0),
        };
    }
}
