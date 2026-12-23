//! Calls into the app's activity (MainActivity.java): the file picker, the share sheet, the
//! microphone permission, the screen's edges, and keeping on while something plays.

use std::path::PathBuf;
use std::sync::Arc;

use jni::objects::{JIntArray, JObject, JObjectArray, JString, JValue};
use jni::refs::Global;
use jni::{Env, JavaVM, jni_sig, jni_str};
use reel_app::system::{Record, System};
use reel_audio::DeviceEntry;
use winit::platform::android::activity::AndroidApp;

#[derive(Clone)]
pub struct Activity(Arc<Inner>);

struct Inner {
    vm: JavaVM,
    object: Global<JObject<'static>>,
}

impl Activity {
    pub fn new(android: &AndroidApp) -> Activity {
        // SAFETY: the process's one Java VM, which outlives the app.
        let vm = unsafe { JavaVM::from_raw(android.vm_as_ptr().cast()) };
        let object = vm
            .attach_current_thread(|env| {
                // SAFETY: the activity is alive while `android_main` starts, and the
                // reference borrowed here is not deleted.
                let this = unsafe { JObject::from_raw(env, android.activity_as_ptr().cast()) };
                let kept = env.new_global_ref(&this);
                let _ = this.into_raw();
                kept
            })
            .expect("a reference to the activity");
        Activity(Arc::new(Inner { vm, object }))
    }

    fn call<T>(
        &self,
        what: &str,
        f: impl FnOnce(&mut Env<'_>, &JObject<'static>) -> jni::errors::Result<T>,
    ) -> Result<T, String> {
        let this = self.0.object.as_obj();
        self.0
            .vm
            .attach_current_thread(|env| {
                let done = f(env, this);
                if env.exception_check() {
                    env.exception_describe();
                    env.exception_clear();
                }
                done
            })
            .map_err(|e| {
                log::warn!("{what}: {e}");
                format!("{what} did not work")
            })
    }

    /// Pixels to keep clear on the left, top, right and bottom.
    pub fn insets(&self) -> [i32; 4] {
        self.call("insets", |env, this| {
            let list = env.call_method(this, jni_str!("insets"), jni_sig!("()[I"), &[])?.l()?;
            let list = JIntArray::cast_local(env, list)?;
            let mut edges = [0; 4];
            list.get_region(env, 0, &mut edges)?;
            Ok(edges)
        })
        .unwrap_or_default()
    }

    /// The app goes behind whatever was in front before it.
    pub fn leave(&self) {
        let _ = self.call("leaving", |env, this| env.call_method(this, jni_str!("leave"), jni_sig!("()V"), &[])?.v());
    }

    /// Something plays or records: the screen stays on, and it goes on in the background.
    pub fn busy(&self, on: bool) {
        let _ = self.call("busy", |env, this| {
            env.call_method(this, jni_str!("busy"), jni_sig!("(Z)V"), &[JValue::Bool(on)])?.v()
        });
    }

    fn texts(&self, method: &'static str) -> Vec<String> {
        self.call(method, |env, this| {
            let name = env.new_string(method)?;
            let list = env
                .call_method(
                    this,
                    jni_str!("texts"),
                    jni_sig!("(Ljava/lang/String;)[Ljava/lang/String;"),
                    &[JValue::Object(&name)],
                )?
                .l()?;
            let list = JObjectArray::<JString<'_>>::cast_local(env, list)?;
            let mut out = Vec::new();
            for i in 0..list.len(env)? {
                out.push(list.get_element(env, i)?.to_string());
            }
            Ok(out)
        })
        .unwrap_or_default()
    }
}

impl System for Activity {
    fn may_record(&self, ask: bool) -> Record {
        let state = self.call("the microphone", |env, this| {
            env.call_method(this, jni_str!("mayRecord"), jni_sig!("(Z)I"), &[JValue::Bool(ask)])?.i()
        });
        match state {
            Ok(0) => Record::Allowed,
            Ok(1) => Record::Asking,
            _ => Record::Refused,
        }
    }

    fn where_to_allow(&self) -> &'static str {
        "the tablet's Settings, Apps, reelsynth, Permissions"
    }

    /// The inputs a person would know: USB first, then a headset, then the tablet's own
    /// microphone. The sound library lists a dozen more that are no microphones.
    fn inputs(&self) -> Vec<DeviceEntry> {
        let entry = |line: String| {
            let mut parts = line.split('\t');
            let (id, channels, label) = (parts.next()?, parts.next()?, parts.next()?);
            let channels = channels.parse().unwrap_or(2).clamp(1, 2);
            Some(DeviceEntry { id: format!("aaudio:{id}"), label: label.into(), detail: String::new(), channels })
        };
        self.texts("inputs").into_iter().filter_map(entry).collect()
    }

    fn pick_audio(&self) -> Result<(), String> {
        self.call("the file picker", |env, this| {
            env.call_method(this, jni_str!("pickAudio"), jni_sig!("()V"), &[])?.v()
        })
    }

    fn picked(&self) -> Vec<PathBuf> {
        self.texts("picked").into_iter().map(PathBuf::from).collect()
    }

    fn share(&self, files: &[PathBuf]) -> Result<(), String> {
        let paths: Option<Vec<&str>> = files.iter().map(|f| f.to_str()).collect();
        let paths = paths.ok_or("the file name cannot be shared")?.join("\n");
        self.call("the share sheet", |env, this| {
            let paths = env.new_string(paths)?;
            env.call_method(this, jni_str!("share"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&paths)])?.v()
        })
    }
}
