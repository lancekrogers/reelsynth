//! The iPad's audio session: one that can both play and record, from launch, so opening the
//! microphone never interrupts what is playing.

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_avf_audio::{
    AVAudioApplication, AVAudioApplicationRecordPermission, AVAudioSession, AVAudioSessionCategoryOptions,
    AVAudioSessionCategoryPlayAndRecord,
};
use reel_app::system::Record;

pub fn start() {
    // SAFETY: the shared session is a process-wide singleton, and the category constant is
    // provided by the system framework the app links.
    unsafe {
        let session = AVAudioSession::sharedInstance();
        let Some(category) = AVAudioSessionCategoryPlayAndRecord else {
            return;
        };
        let options =
            AVAudioSessionCategoryOptions::DefaultToSpeaker | AVAudioSessionCategoryOptions::AllowBluetoothA2DP;
        if let Err(e) = session.setCategory_withOptions_error(category, options) {
            log::warn!("audio session category: {}", e.localizedDescription());
        }
        if let Err(e) = session.setActive_error(true) {
            log::warn!("audio session: {}", e.localizedDescription());
        }
    }
}

/// The name of the input in use: "iPad Microphone", or the interface plugged in.
pub fn input_name() -> Option<String> {
    // SAFETY: reads the shared session's current route.
    unsafe {
        let inputs = AVAudioSession::sharedInstance().currentRoute().inputs();
        inputs.iter().next().map(|p| p.portName().to_string())
    }
}

/// Whether the app may record. With `ask`, the system asks the person if it never has.
pub fn may_record(ask: bool) -> Record {
    // SAFETY: the shared application object, and a block that is copied by the callee.
    unsafe {
        match AVAudioApplication::sharedInstance().recordPermission() {
            AVAudioApplicationRecordPermission::Granted => Record::Allowed,
            AVAudioApplicationRecordPermission::Denied => Record::Refused,
            _ => {
                if ask {
                    let answered = RcBlock::new(|yes: Bool| {
                        log::info!("microphone allowed: {}", yes.as_bool());
                    });
                    AVAudioApplication::requestRecordPermissionWithCompletionHandler(&answered);
                }
                Record::Asking
            }
        }
    }
}
