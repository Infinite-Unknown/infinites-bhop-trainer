//! Hold space (or your own button) in Roblox and it taps space for you, over and over.
//! Hold a strafe key and it presses the movement keys that match your mouse, or moves the
//! mouse for you too. An overlay shows the keys on top of the game, and can teach moves.
//! Build the app: ./build.sh    Tests: cargo test

mod coach;
mod configs;
mod controls;
mod course;
mod flight;
mod hop;
mod keys;
mod learn;
mod look;
mod overlay;
mod pictures;
mod settings;
mod strafe;
mod swing;
mod window;

use std::panic::catch_unwind;
use std::process::exit;
use std::ptr::NonNull;
use std::sync::{Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace,
    NSWorkspaceApplicationKey, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_foundation::{NSActivityOptions, NSNotification, NSProcessInfo, ns_string};

const ROBLOX: &str = "com.roblox.RobloxPlayer";

static HOPPER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

fn is_game(app: &NSRunningApplication, game: &str) -> bool {
    app.bundleIdentifier().is_some_and(|id| id.to_string() == game)
}

fn set_in_game(in_game: bool) {
    keys::update(|state| {
        state.in_game = in_game;
        if !in_game {
            state.stop();
        }
    });
    window::refresh_soon();
}

/// Notices when the user switches to or away from the game.
fn watch_front_app(game: String) {
    let workspace = NSWorkspace::sharedWorkspace();
    let front = workspace.frontmostApplication();
    set_in_game(front.is_some_and(|app| is_game(&app, &game)));

    let on_switch = RcBlock::new(move |note: NonNull<NSNotification>| {
        autoreleasepool(|_| {
            // SAFETY: the system passes a valid notification for the length of this call.
            let info = unsafe { note.as_ref() }.userInfo();
            // SAFETY: this constant is set by AppKit before any code of ours runs.
            let app = info.and_then(|i| i.objectForKey(unsafe { NSWorkspaceApplicationKey }));
            let app = app.and_then(|a| a.downcast::<NSRunningApplication>().ok());
            set_in_game(app.is_some_and(|a| is_game(&a, &game)));
        });
    });
    // SAFETY: the block matches the expected type and only touches locked state and an owned
    // String. The notification centre keeps the observer alive until the app exits.
    unsafe {
        workspace.notificationCenter().addObserverForName_object_queue_usingBlock(
            Some(NSWorkspaceDidActivateApplicationNotification),
            None,
            None,
            &on_switch,
        );
    }
}

/// Lets go of the strafe keys and finishes the current tap, so no key is left stuck down.
fn finish_hopping() {
    keys::update(|state| {
        state.stop();
        state.quit = true;
    });
    let hopper = HOPPER.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(hopper) = hopper {
        let _ = hopper.join();
    }
}

fn main() {
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    hop::update(|state| {
        state.configs = settings::load();
        state.look = settings::load_look();
        state.lesson = settings::load_lesson();
    });

    // Pass another bundle ID to try it with a different app.
    let game = std::env::args().nth(1).filter(|arg| !arg.starts_with('-'));
    autoreleasepool(|_| watch_front_app(game.unwrap_or_else(|| ROBLOX.to_owned())));

    // macOS slows down apps in the background, and that is where we are during a game.
    let _on_time = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical,
        ns_string!("Taps have to be on time"),
    );

    window::open(&app, mtm);
    keys::has_permission(true);
    thread::spawn(keys::watch_loop);
    thread::spawn(keys::steer_loop);
    let hopper = thread::spawn(|| {
        // If this ever crashes, quit so the space bar works normally again.
        if catch_unwind(keys::hop_loop).is_err() {
            exit(1);
        }
    });
    *HOPPER.lock().unwrap_or_else(PoisonError::into_inner) = Some(hopper);

    // Ctrl+C or a polite kill: quit the same way as Cmd+Q.
    ctrlc::set_handler(|| {
        DispatchQueue::main().exec_async(|| {
            let mtm = MainThreadMarker::new().expect("the main queue runs on the main thread");
            NSApplication::sharedApplication(mtm).terminate(None);
        });
    })
    .expect("could not set up Ctrl+C");

    app.run();
}
