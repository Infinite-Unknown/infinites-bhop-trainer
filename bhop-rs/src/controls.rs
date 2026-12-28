//! Small helpers that build the window's labels, buttons and sliders.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSBezierPath, NSButton, NSColor, NSFont, NSFontWeight, NSFontWeightRegular,
    NSFontWeightSemibold, NSImage, NSLayoutAttribute, NSLayoutConstraint, NSSegmentSwitchTracking,
    NSSegmentedControl, NSSlider, NSStackView, NSSwitch, NSTextAlignment, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString, ns_string};

pub struct Slider {
    pub row: Retained<NSStackView>,
    slider: Retained<NSSlider>,
    value: Retained<NSTextField>,
    /// Goes back to the default. Only there if it is not on it.
    reset: Retained<NSButton>,
    mark: Retained<Mark>,
    default: u32,
}

impl Slider {
    /// `words` says what an amount means, like "25 ms".
    pub fn show(&self, amount: u32, words: impl Fn(u32) -> String) {
        self.slider.setIntegerValue(amount as isize);
        self.value.setStringValue(&NSString::from_str(&words(amount)));
        let back = NSString::from_str(&format!("Back to {}", words(self.default)));
        self.reset.setToolTip(Some(&back));
        self.reset.setAccessibilityLabel(Some(&back));
        self.reset.setHidden(amount == self.default);
        self.mark.setHidden(amount == self.default);
    }

    /// There is nothing to go back to right now.
    pub fn hide_reset(&self) {
        self.reset.setHidden(true);
    }

    pub fn amount(&self) -> u32 {
        self.slider.doubleValue().round() as u32
    }
}

define_class!(
    /// A small line on a slider, at its default. It is not there while the knob is.
    // SAFETY: NSView may be subclassed, and there is no Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = (Retained<NSSlider>, u32)]
    struct Mark;

    impl Mark {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let (slider, default) = self.ivars();
            let part = (f64::from(*default) - slider.minValue()) / (slider.maxValue() - slider.minValue());
            // The middle of the knob never gets to the very end.
            let (NSSize { width, height }, knob) = (self.bounds().size, slider.knobThickness());
            let place = NSPoint::new(knob / 2.0 + (width - knob) * part - 1.0, height / 2.0 - 8.0);
            // A gray that shows up in light and dark mode. System colors nearly vanish on the glass.
            NSColor::colorWithSRGBRed_green_blue_alpha(0.62, 0.62, 0.64, 1.0).setFill();
            NSBezierPath::fillRect(NSRect::new(place, NSSize::new(2.0, 16.0)));
        }

        /// The mouse is for the slider below.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, _place: NSPoint) -> Option<Retained<NSView>> {
            None
        }
    }
);

impl Mark {
    fn new(slider: Retained<NSSlider>, default: u32, mtm: MainThreadMarker) -> Retained<Self> {
        let mark = Self::alloc(mtm).set_ivars((slider, default));
        // SAFETY: NSView's plain init is always fine to call.
        unsafe { msg_send![super(mark), init] }
    }
}

// SAFETY (both): constants set by AppKit before any code of ours runs.
pub fn regular() -> NSFontWeight {
    unsafe { NSFontWeightRegular }
}
pub fn semibold() -> NSFontWeight {
    unsafe { NSFontWeightSemibold }
}

pub fn label(text: &NSString, size: f64, weight: NSFontWeight, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(text, mtm);
    label.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
    label
}

/// A right-aligned number whose digits do not wobble as it changes.
pub fn label_digits(mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(ns_string!(""), mtm);
    label.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(13.0, regular())));
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    label.setAlignment(NSTextAlignment::Right);
    label
}

pub fn row(views: &[&NSView], mtm: MainThreadMarker) -> Retained<NSStackView> {
    let row = NSStackView::stackViewWithViews(&NSArray::from_slice(views), mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setAlignment(NSLayoutAttribute::CenterY);
    row
}

// SAFETY (for the next five): the target must live as long as the app, and the action must be
// a method on it that takes the kind of control made here. The window's controller is both.

pub fn button(title: &NSString, action: Sel, target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSButton> {
    unsafe { NSButton::buttonWithTitle_target_action(title, Some(target), Some(action), mtm) }
}

pub fn segments(labels: &[&str], action: Sel, target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSSegmentedControl> {
    let labels: Vec<_> = labels.iter().map(|label| NSString::from_str(label)).collect();
    unsafe {
        NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
            &NSArray::from_retained_slice(&labels),
            NSSegmentSwitchTracking::SelectOne,
            Some(target),
            Some(action),
            mtm,
        )
    }
}

pub fn mode_picker(name: &str, action: Sel, target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSSegmentedControl> {
    let picker = segments(&["Hold", "Toggle"], action, target, mtm);
    picker.setAccessibilityLabel(Some(&NSString::from_str(&format!("How {name} works"))));
    picker
}

pub fn slider(
    name: &NSString,
    meaning: &NSString,
    (min, max): (u32, u32),
    default: u32,
    action: Sel,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Slider {
    let slider = unsafe {
        NSSlider::sliderWithValue_minValue_maxValue_target_action(
            f64::from(min),
            f64::from(min),
            f64::from(max),
            Some(target),
            Some(action),
            mtm,
        )
    };
    slider.setAccessibilityLabel(Some(meaning));
    slider.setToolTip(Some(meaning));
    let label = label(name, 13.0, regular(), mtm);
    fix_width(&label, 52.0);
    let value = label_digits(mtm);
    fix_width(&value, 52.0);
    let reset = button(ns_string!(""), sel!(resetSlider:), target, mtm);
    reset.setTag(default as isize);
    reset.setBordered(false);
    let picture =
        NSImage::imageWithSystemSymbolName_accessibilityDescription(ns_string!("arrow.counterclockwise"), None);
    reset.setImage(picture.as_deref());
    reset.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    fix_width(&reset, 18.0);
    let row = row(&[&label, &slider, &value, &reset], mtm);
    row.setSpacing(8.0);
    row.setDetachesHiddenViews(false); // or the slider jumps under the mouse

    let mark = Mark::new(slider.clone(), default, mtm);
    mark.setTranslatesAutoresizingMaskIntoConstraints(false);
    row.addSubview(&mark);
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
        mark.leadingAnchor().constraintEqualToAnchor(&slider.leadingAnchor()),
        mark.trailingAnchor().constraintEqualToAnchor(&slider.trailingAnchor()),
        mark.topAnchor().constraintEqualToAnchor(&slider.topAnchor()),
        mark.bottomAnchor().constraintEqualToAnchor(&slider.bottomAnchor()),
    ]));
    Slider { row, slider, value, reset, mark, default }
}

/// The slider next to this reset button goes back to its default, as if the user did it.
pub fn reset_slider(button: &NSButton) {
    // SAFETY: we only look at it, on the main thread.
    let Some(row) = (unsafe { button.superview() }) else { return };
    if let Some(slider) = row.subviews().iter().find_map(|view| view.downcast::<NSSlider>().ok()) {
        slider.setIntegerValue(button.tag());
        // SAFETY: the action and target that `slider` checked.
        unsafe { slider.sendAction_to(slider.action(), slider.target().as_deref()) };
    }
}

/// An on/off switch. `meaning` is what a screen reader says.
pub fn switch(meaning: &NSString, action: Sel, target: &AnyObject, mtm: MainThreadMarker) -> Retained<NSSwitch> {
    let switch = NSSwitch::new(mtm);
    unsafe {
        switch.setTarget(Some(target));
        switch.setAction(Some(action));
    }
    switch.setAccessibilityLabel(Some(meaning));
    switch
}

/// Rows from top to bottom, each with its own space after it.
pub fn column(rows: &[(&NSView, f64)], mtm: MainThreadMarker) -> Retained<NSStackView> {
    let column = NSStackView::new(mtm);
    column.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    column.setAlignment(NSLayoutAttribute::Leading);
    for &(view, space_after) in rows {
        column.addArrangedSubview(view);
        column.setCustomSpacing_afterView(space_after, view);
    }
    column
}

/// Empty space that soaks up whatever width is left.
pub fn spacer(mtm: MainThreadMarker) -> Retained<NSView> {
    NSView::new(mtm)
}

pub fn fix_width(view: &NSView, width: f64) {
    view.widthAnchor().constraintEqualToConstant(width).setActive(true);
}

