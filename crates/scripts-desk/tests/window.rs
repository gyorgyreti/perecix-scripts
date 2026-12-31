//! The buttons and fields of a real window on the Mac: its own, so it needs no permission. It is outside the screens, and
//! takes the keyboard from nobody.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    mac::main();
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSButton, NSSecureTextField, NSTextField, NSView, NSWindow, NSWindowStyleMask};
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
    use std::cell::Cell;

    struct Said {
        label: Retained<NSTextField>,
        times: Cell<u32>,
    }
    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = Said]
        struct Target;
        impl Target {
            #[unsafe(method(save:))]
            fn save(&self, _sender: Option<&AnyObject>) {
                let s = self.ivars();
                s.times.set(s.times.get() + 1);
                s.label.setStringValue(&NSString::from_str(&format!("Saved {}", s.times.get())));
            }
        }
    );

    fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
    }

    pub fn main() {
        let m = MainThreadMarker::new().unwrap();
        let app = NSApplication::sharedApplication(m);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;
        let w = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(m), rect(-9000.0, 100.0, 400.0, 300.0), style, NSBackingStoreType::Buffered, false) };
        unsafe { w.setReleasedWhenClosed(false) };
        w.setTitle(&NSString::from_str("Perecix trial window"));
        let view = w.contentView().unwrap();
        let add = |v: &NSView, r: NSRect| {
            v.setFrame(r);
            view.addSubview(v);
        };
        let text = |t: &str| NSString::from_str(t);
        // No link between the label and its field, as in many programs.
        add(&NSTextField::labelWithString(&text("Name:"), m), rect(10.0, 250.0, 80.0, 20.0));
        add(&NSTextField::textFieldWithString(&text("Made-up"), m), rect(100.0, 250.0, 200.0, 22.0));
        let secret = NSSecureTextField::new(m);
        secret.setStringValue(&text("made-up secret"));
        add(&secret, rect(100.0, 210.0, 200.0, 22.0));
        let label = NSTextField::labelWithString(&text("-"), m);
        add(&label, rect(10.0, 100.0, 200.0, 20.0));
        let target: Retained<Target> = unsafe { msg_send![super(Target::alloc(m).set_ivars(Said { label, times: Cell::new(0) })), init] };
        let button = |t: &str, action| unsafe { NSButton::buttonWithTitle_target_action(&text(t), Some(&target), action, m) };
        add(&button("Save", Some(sel!(save:))), rect(10.0, 10.0, 90.0, 30.0));
        let not = button("Not now", None);
        not.setEnabled(false);
        add(&not, rect(110.0, 10.0, 90.0, 30.0));
        w.orderBack(None);
        scripts_desk::prepare();
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(40));
            println!("the trial did not end");
            std::process::exit(2);
        });
        app.finishLaunching();
        // On this thread: what is asked of its own process is done on the thread that asks.
        let r = scripts_desk::own_window_trial("Perecix trial window");
        println!("the window of the trial: {}", r.as_ref().map_or_else(|e| e.as_str(), |()| "ok"));
        std::process::exit(i32::from(r.is_err()));
    }
}
