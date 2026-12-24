use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSBorderType, NSBox, NSBoxType, NSColor, NSFont, NSPanel, NSScreen, NSStatusWindowLevel,
    NSTextField, NSTitlePosition, NSView, NSWindowCollectionBehavior, NSWindowSharingType, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::macos::on_main;

const AMBER: (f64, f64, f64) = (0.898, 0.643, 0.275);
const NIGHT: (f64, f64, f64) = (0.078, 0.071, 0.063);
const PAPER: (f64, f64, f64) = (0.957, 0.937, 0.902);
const AROUND: f64 = 6.0;
const SIDE: f64 = 16.0;
const TALL: f64 = 34.0;
const GAP: f64 = 10.0;
const WORKING: &str = "Orryn is working. Press Esc twice to stop";

#[derive(Default)]
struct Shown {
    pill: Option<Retained<NSPanel>>,
    marks: Vec<Retained<NSPanel>>,
}

thread_local! {
    static SHOWN: RefCell<Shown> = RefCell::default();
}

fn color((red, green, blue): (f64, f64, f64), alpha: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, alpha)
}

fn panel(mtm: MainThreadMarker, frame: NSRect, view: &NSView) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        frame,
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(false);
    panel.setIgnoresMouseEvents(true);
    panel.setHidesOnDeactivate(false);
    panel.setSharingType(NSWindowSharingType::None);
    panel.setLevel(NSStatusWindowLevel);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary,
    );
    panel.setContentView(Some(view));
    panel.orderFrontRegardless();
    panel
}

fn shape(mtm: MainThreadMarker, size: NSSize, radius: f64, edge: f64, fill: &NSColor) -> Retained<NSBox> {
    let shape = NSBox::initWithFrame(NSBox::alloc(mtm), NSRect::new(NSPoint::ZERO, size));
    shape.setBoxType(NSBoxType::Custom);
    shape.setTitlePosition(NSTitlePosition::NoTitle);
    #[allow(deprecated)]
    shape.setBorderType(NSBorderType::LineBorder);
    shape.setContentViewMargins(NSSize::ZERO);
    shape.setBorderWidth(edge);
    shape.setBorderColor(&color(AMBER, 1.0));
    shape.setCornerRadius(radius);
    shape.setFillColor(fill);
    shape
}

fn label(mtm: MainThreadMarker, text: &str) -> (Retained<NSBox>, NSSize) {
    let words = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    words.setFont(Some(&NSFont::systemFontOfSize(13.0)));
    words.setTextColor(Some(&color(PAPER, 1.0)));
    words.sizeToFit();
    let own = words.frame().size;
    let size = NSSize::new(own.width + SIDE * 2.0, TALL);
    words.setFrameOrigin(NSPoint::new(SIDE, (TALL - own.height) / 2.0));
    let card = shape(mtm, size, TALL / 2.0, 1.0, &color(NIGHT, 0.96));
    card.addSubview(&words);
    (card, size)
}

fn hide(panels: impl IntoIterator<Item = Retained<NSPanel>>) {
    for panel in panels {
        panel.orderOut(None);
    }
}

pub fn pill(on: bool) {
    on_main(move |mtm| {
        SHOWN.with_borrow_mut(|shown| {
            hide(shown.pill.take());
            let Some(screen) = NSScreen::mainScreen(mtm).filter(|_| on) else {
                return;
            };
            let room = screen.visibleFrame();
            let (card, size) = label(mtm, WORKING);
            let at = NSPoint::new(room.origin.x + (room.size.width - size.width) / 2.0, room.origin.y + 24.0);
            shown.pill = Some(panel(mtm, NSRect::new(at, size), &card));
        });
    });
}

pub fn mark(place: Option<(f64, f64, f64, f64)>, say: &str) {
    let say = say.to_string();
    on_main(move |mtm| {
        SHOWN.with_borrow_mut(|shown| {
            hide(shown.marks.drain(..));
            let screens = NSScreen::screens(mtm);
            let Some(((x, y, wide, high), first)) = place.zip(screens.firstObject()) else {
                return;
            };
            let whole = first.frame().size;
            let size = NSSize::new(wide + AROUND * 2.0, high + AROUND * 2.0);
            let at = NSPoint::new(x - AROUND, whole.height - y - high - AROUND);
            let ring = shape(mtm, size, 10.0, 3.0, &color(AMBER, 0.12));
            shown.marks.push(panel(mtm, NSRect::new(at, size), &ring));
            if say.is_empty() {
                return;
            }
            let (card, own) = label(mtm, &say);
            let left = (at.x + (size.width - own.width) / 2.0).clamp(GAP, (whole.width - own.width - GAP).max(GAP));
            let below = at.y - own.height - GAP;
            let up = if below > GAP { below } else { at.y + size.height + GAP };
            shown.marks.push(panel(mtm, NSRect::new(NSPoint::new(left, up), own), &card));
        });
    });
}
