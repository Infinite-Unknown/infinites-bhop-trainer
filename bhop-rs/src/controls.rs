//! Small helpers that build the window's labels, buttons and sliders.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSColor, NSFont, NSFontWeight, NSFontWeightRegular,
    NSFontWeightSemibold, NSLayoutAttribute, NSSegmentSwitchTracking, NSSegmentedControl, NSSlider,
    NSStackView, NSSwitch, NSTextAlignment, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSArray, NSString, ns_string};

pub struct Slider {
    pub row: Retained<NSStackView>,
    slider: Retained<NSSlider>,
    value: Retained<NSTextField>,
}

impl Slider {
    pub fn show(&self, amount: u32, text: &str) {
        self.slider.setIntegerValue(amount as isize);
        self.value.setStringValue(&NSString::from_str(text));
    }

    pub fn amount(&self) -> u32 {
        self.slider.doubleValue().round() as u32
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
    let row = row(&[&label, &slider, &value], mtm);
    row.setSpacing(10.0);
    Slider { row, slider, value }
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

