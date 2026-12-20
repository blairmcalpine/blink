//! The message pump for the tray and hotkey thread.

use std::time::Duration;

#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
    TranslateMessage, WM_QUIT,
};

#[cfg(target_os = "macos")]
static REOPEN_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Returns `true` if macOS delivered an `applicationShouldHandleReopen` event
/// (for example, double-clicking `blink.app` in Finder while it is running)
/// since the last call.
#[cfg(target_os = "macos")]
#[must_use]
pub fn take_reopen_request() -> bool {
    REOPEN_REQUESTED.swap(false, std::sync::atomic::Ordering::AcqRel)
}

#[cfg(target_os = "macos")]
fn install_reopen_delegate(app: &objc2_app_kit::NSApplication, mtm: objc2::MainThreadMarker) {
    use std::cell::RefCell;

    use objc2::rc::Retained;
    use objc2::runtime::ProtocolObject;
    use objc2::{MainThreadOnly, define_class, msg_send};
    use objc2_app_kit::{NSApplication, NSApplicationDelegate};
    use objc2_foundation::{NSObject, NSObjectProtocol};

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "BlinkAppDelegate"]
        struct BlinkAppDelegate;

        unsafe impl NSObjectProtocol for BlinkAppDelegate {}

        unsafe impl NSApplicationDelegate for BlinkAppDelegate {
            #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
            fn application_should_handle_reopen_has_visible_windows(
                &self,
                _sender: &NSApplication,
                _flag: bool,
            ) -> bool {
                REOPEN_REQUESTED.store(true, std::sync::atomic::Ordering::Release);
                true
            }
        }
    );

    thread_local! {
        static DELEGATE: RefCell<Option<Retained<BlinkAppDelegate>>> = const { RefCell::new(None) };
    }

    DELEGATE.with(|slot| {
        if slot.borrow().is_some() {
            return;
        }
        let this = BlinkAppDelegate::alloc(mtm).set_ivars(());
        // SAFETY: `NSObject`'s `init` initializes the superclass cleanly.
        let delegate: Retained<BlinkAppDelegate> = unsafe { msg_send![super(this), init] };
        app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        *slot.borrow_mut() = Some(delegate);
    });
}

/// Dispatches the calling thread's queued window/run-loop events, waits up to
/// `timeout` for more, and dispatches those too.
///
/// On Windows, the tray icon's and global hotkey's hidden windows only receive
/// messages while the thread pumps. On macOS, `tray-icon` and `global-hotkey`
/// deliver events on the main `CFRunLoop`. Returns `false` once the loop is
/// asked to quit.
#[must_use]
pub fn pump_messages(timeout: Duration) -> bool {
    #[cfg(windows)]
    {
        if !dispatch_queued() {
            return false;
        }
        // INFINITE is u32::MAX; anything that long is capped just below it.
        let millis = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: no handles are passed, so the call only waits on this thread's
        // message queue for at most `millis`. The result (a message arrived, or
        // the wait timed out) is irrelevant: the queue is drained either way.
        let _wake = unsafe { MsgWaitForMultipleObjects(None, false, millis, QS_ALLINPUT) };
        dispatch_queued()
    }
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::{NSApplication, NSEventMask};
        use objc2_foundation::{NSDate, NSDefaultRunLoopMode};

        let Some(mtm) = MainThreadMarker::new() else {
            use core_foundation_sys::runloop::{
                CFRunLoopRunInMode, kCFRunLoopDefaultMode, kCFRunLoopRunStopped,
            };

            let seconds = timeout.as_secs_f64();
            // SAFETY: `kCFRunLoopDefaultMode` is a static CFStringRef constant.
            let status = unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, seconds, 1) };
            return status != kCFRunLoopRunStopped;
        };

        let app = NSApplication::sharedApplication(mtm);
        install_reopen_delegate(&app, mtm);
        let deadline = NSDate::dateWithTimeIntervalSinceNow(timeout.as_secs_f64());
        // SAFETY: `NSDefaultRunLoopMode` is a static NSString constant.
        let mode = unsafe { NSDefaultRunLoopMode };
        let mut wait_until = Some(deadline);
        while let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
            NSEventMask::Any,
            wait_until.as_deref(),
            mode,
            true,
        ) {
            app.sendEvent(&event);
            app.updateWindows();
            // After processing the first event, drain any already-queued ones
            // without sleeping again.
            wait_until = None;
        }
        true
    }
}

/// Dispatches every message already in the queue. `false` on `WM_QUIT`.
#[cfg(windows)]
fn dispatch_queued() -> bool {
    let mut msg = MSG::default();
    loop {
        // SAFETY: `msg` is a valid, writable MSG; a `None` window retrieves
        // messages for any window of this thread plus thread messages.
        let got = unsafe { PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE) };
        if !got.as_bool() {
            return true;
        }
        if msg.message == WM_QUIT {
            return false;
        }
        // SAFETY: `msg` was just filled in by PeekMessageW. The return value
        // only says whether a character message was posted.
        let _translated = unsafe { TranslateMessage(&raw const msg) };
        // SAFETY: as above; the window procedure's result is not needed.
        let _result = unsafe { DispatchMessageW(&raw const msg) };
    }
}
