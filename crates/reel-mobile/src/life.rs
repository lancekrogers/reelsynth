//! The moments iOS tells the app about: losing the screen, after which the app may be ended
//! without another word, and getting it back.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2_foundation::{NSNotification, NSNotificationCenter, NSNotificationName, NSTimer};
use objc2_ui_kit::{
    UIApplicationDidEnterBackgroundNotification, UIApplicationWillEnterForegroundNotification,
    UIApplicationWillResignActiveNotification,
};
use reel_app::tablet::TabletApp;

/// Between two looks at what is at work out of sight, in seconds.
const LOOK: f64 = 0.5;

type App = Rc<RefCell<TabletApp>>;

fn on(name: &NSNotificationName, what: &'static str, app: &App, act: fn(&App) -> Result<(), String>) {
    let app = app.clone();
    let block = RcBlock::new(move |_: NonNull<NSNotification>| match act(&app) {
        Ok(()) => log::info!("{what}"),
        Err(e) => log::warn!("{what}: {e}"),
    });
    // SAFETY: UIKit posts these on the main thread, where the block (and the app it holds)
    // lives; with no queue given it runs there at once. The observer is kept for good.
    unsafe {
        let token = NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(name),
            None,
            None,
            &block,
        );
        std::mem::forget(token);
    }
}

fn with(app: &App, f: impl FnOnce(&mut TabletApp) -> Result<(), String>) -> Result<(), String> {
    app.try_borrow_mut().map_err(|_| "the app was busy".to_string()).and_then(|mut a| f(&mut a))
}

fn background(app: &App) -> Result<(), String> {
    with(app, |a| {
        a.background();
        Ok(())
    })?;
    let app = app.clone();
    let look = RcBlock::new(move |timer: NonNull<NSTimer>| {
        let more = app.try_borrow_mut().map_or(true, |mut a| a.watch());
        if !more {
            // SAFETY: the timer calling the block is alive.
            unsafe { timer.as_ref() }.invalidate();
            log::info!("nothing to look after out of sight");
        }
    });
    // SAFETY: made on the main thread, whose run loop calls the block there.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(LOOK, true, &look) };
    Ok(())
}

pub fn watch(app: &App) {
    // SAFETY: constants UIKit provides.
    let (inactive, hidden, shown) = unsafe {
        (
            UIApplicationWillResignActiveNotification,
            UIApplicationDidEnterBackgroundNotification,
            UIApplicationWillEnterForegroundNotification,
        )
    };
    let hide = |app: &App| {
        with(app, |a| {
            a.hide();
            Ok(())
        })
    };
    on(inactive, "leaving the screen, saved", app, hide);
    on(hidden, "in the background, saved", app, background);
    on(shown, "on the screen again", app, |app| {
        // Another app may have had the sound meanwhile.
        crate::sound::start();
        with(app, TabletApp::foreground)
    });
}
