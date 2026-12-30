//! Associate a pick map with the drawable acquired by Pixels::render.
//! The window owns this layer. Other Metal layers keep their normal behaviour.
use super::{pending_drawables, Submission};
use block2::RcBlock;
use objc2::{
    define_class, msg_send,
    rc::{Retained, Weak},
    runtime::ProtocolObject,
    ClassType,
};
use objc2_app_kit::{NSEventType, NSView};
use objc2_metal::MTLDrawable;
use objc2_quartz_core::{kCAGravityTopLeft, CACurrentMediaTime, CAMetalDrawable, CAMetalLayer};
use std::{cell::Cell, ptr::NonNull};
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

thread_local! {
    // Pixels acquires a drawable synchronously on the calling thread.
    static NEXT: Cell<Option<Submission>> = const { Cell::new(None) };
}

define_class!(
    // The layer adds no instance data and inherits Core Animation's lifecycle.
    #[unsafe(super(CAMetalLayer))]
    #[name = "OpenYRDisplayLayer"]
    struct DisplayLayer;

    impl DisplayLayer {
        // Match CAMetalLayer's nullable, autoreleased return value.
        #[unsafe(method_id(nextDrawable))]
        fn next_drawable(&self) -> Option<Retained<ProtocolObject<dyn CAMetalDrawable>>> {
            // SAFETY: This is CAMetalLayer's nextDrawable implementation and signature.
            let drawable: Option<Retained<ProtocolObject<dyn CAMetalDrawable>>> =
                unsafe { msg_send![super(self), nextDrawable] };
            if let Some(drawable) = &drawable {
                observe(drawable);
            }
            drawable
        }
    }
);

fn observe(drawable: &ProtocolObject<dyn CAMetalDrawable>) {
    let identity = std::ptr::from_ref(drawable).addr();
    if let Some(submission) = NEXT.take() {
        // A weak reference leaves the drawable pool available to Metal.
        pending_drawables::acquire(
            identity,
            Some((
                submission.clone(),
                pending_drawables::Drawable::Metal(Weak::new(drawable)),
                CACurrentMediaTime(),
            )),
        );
        let callback = RcBlock::new(move |ptr: NonNull<ProtocolObject<dyn MTLDrawable>>| {
            // SAFETY: Metal supplies a live drawable for the duration of this call.
            let time = unsafe { ptr.as_ref() }.presentedTime();
            submission.presented(time);
        });
        // SAFETY: Metal copies this block before returning. The callback
        // owns only an atomic timestamp and never touches the app or view.
        unsafe { drawable.addPresentedHandler(RcBlock::as_ptr(&callback)) };
    } else {
        pending_drawables::acquire(identity, None);
    }
}

fn appkit_view(window: &Window) -> Option<Retained<NSView>> {
    let handle = window.window_handle().ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // SAFETY: Both callers run on the main thread. The borrowed AppKit
    // handle keeps the window's NSView alive while we retain it.
    unsafe { Retained::retain(handle.ns_view.cast::<NSView>().as_ptr()) }
}

pub(crate) fn current_press(window: &Window) -> Option<(f64, (f64, f64))> {
    let view = appkit_view(window)?;
    let native = view.window()?;
    let event = native.currentEvent()?;
    if event.r#type() != NSEventType::LeftMouseDown || event.windowNumber() != native.windowNumber()
    {
        return None;
    }
    // Match winit's CursorMoved conversion for this same mouse event.
    let point = view.convertPoint_fromView(event.locationInWindow(), None);
    let scale = window.scale_factor();
    Some((event.timestamp(), (point.x * scale, point.y * scale)))
}

pub(crate) fn install(window: &Window) {
    if !objc2::available!(macos = 10.15.4) {
        return;
    }
    let Some(view) = appkit_view(window) else {
        return;
    };
    // SAFETY: The subclass inherits CAMetalLayer's new initializer.
    let layer: Retained<DisplayLayer> = unsafe { msg_send![DisplayLayer::class(), new] };
    layer.setFrame(view.bounds());
    layer.setContentsScale(window.scale_factor());
    // SAFETY: QuartzCore exports this immutable string for the process lifetime.
    layer.setContentsGravity(unsafe { kCAGravityTopLeft });
    view.setLayer(Some(&layer));
    view.setWantsLayer(true);
}

pub(super) fn render(pixels: &pixels::Pixels<'_>, submission: Submission) -> bool {
    NEXT.set(Some(submission));
    let rendered = pixels.render().is_ok();
    // A backend that did not use our layer must keep immediate picking.
    NEXT.take().is_none() && rendered
}
