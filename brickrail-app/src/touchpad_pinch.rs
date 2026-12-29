//! A touchpad pinch on Linux. WebKitGTK answers one by magnifying the whole
//! page and tells the page nothing, where a browser sends the page a wheel
//! event with the control key held and leaves the zoom to it. This keeps
//! the pinch from WebKit and sends the page what a browser would.

use std::cell::Cell;

use gtk::glib::Propagation;
use gtk::prelude::*;
use tauri::WebviewWindow;

/// A wheel event's `deltaY` for a pinch that scales by `e`, as browsers
/// report it.
const WHEEL_DELTA_PER_E_FOLD: f64 = 100.0;

/// Makes every touchpad pinch over the window's webview reach the page as
/// control-wheel events.
pub fn send_pinches_to_page_as_wheel_events(window: &WebviewWindow) -> tauri::Result<()> {
    let page = window.clone();
    window.with_webview(move |platform_webview| {
        // A pinch event carries its scale since the pinch began.
        let previous_scale = Cell::new(1.0);
        platform_webview.inner().connect_event(move |_, event| {
            let Some(pinch) = event.downcast_ref::<gdk::EventTouchpadPinch>() else {
                return Propagation::Proceed;
            };
            // The events that begin and end a pinch carry no scale of their
            // own: only an update says how far the pinch has come.
            let phase = i32::from(AsRef::<gdk::ffi::GdkEventTouchpadPinch>::as_ref(pinch).phase);
            if phase == gdk::ffi::GDK_TOUCHPAD_GESTURE_PHASE_BEGIN {
                previous_scale.set(1.0);
            }
            let scale = pinch.scale();
            let scaled_by = scale / previous_scale.get();
            if phase == gdk::ffi::GDK_TOUCHPAD_GESTURE_PHASE_UPDATE
                && scale > 0.0
                && scaled_by.is_finite()
                && scaled_by != 1.0
            {
                previous_scale.set(scale);
                let (x, y) = pinch.position();
                let delta_y = -WHEEL_DELTA_PER_E_FOLD * scaled_by.ln();
                let dispatch_wheel_event = format!(
                    "document.elementFromPoint({x}, {y})?.dispatchEvent(new WheelEvent('wheel', \
                     {{ deltaY: {delta_y}, clientX: {x}, clientY: {y}, ctrlKey: true, \
                     bubbles: true, cancelable: true }}))"
                );
                if let Err(error) = page.eval(dispatch_wheel_event) {
                    log::warn!("a pinch did not reach the page: {error}");
                }
            }
            Propagation::Stop
        });
    })
}
