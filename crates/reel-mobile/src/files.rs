//! What the panel asks of the iPad: the microphone, the Files picker and the share sheet.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSString, NSURL};
use objc2_ui_kit::{
    UIActivityViewController, UIApplication, UIDocumentPickerDelegate, UIDocumentPickerViewController,
    UIViewController, UIWindowScene,
};
use objc2_uniform_type_identifiers::UTType;
use reel_app::system::{Record, System};
use reel_audio::DeviceEntry;

type Picked = Rc<RefCell<Vec<PathBuf>>>;

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this type has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Picked]
    struct PickerDelegate;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for PickerDelegate {}

    // SAFETY: the signature is the protocol's.
    unsafe impl UIDocumentPickerDelegate for PickerDelegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn picked(&self, _picker: &UIDocumentPickerViewController, urls: &NSArray<NSURL>) {
            let paths = urls.iter().filter_map(|u| u.path());
            let mut list = self.ivars().borrow_mut();
            list.extend(paths.map(|p| PathBuf::from(p.to_string())));
            log::info!("{} file(s) chosen", list.len());
        }
    }
);

pub struct Ipad {
    main: MainThreadMarker,
    picked: Picked,
    delegate: Retained<PickerDelegate>,
}

impl Ipad {
    pub fn new(main: MainThreadMarker) -> Ipad {
        let picked = Picked::default();
        let this = PickerDelegate::alloc(main).set_ivars(picked.clone());
        // SAFETY: NSObject's init.
        let delegate = unsafe { msg_send![super(this), init] };
        Ipad { main, picked, delegate }
    }

    /// The view controller to show a sheet over; none while another sheet is up.
    fn front(&self) -> Result<Retained<UIViewController>, String> {
        let root = UIApplication::sharedApplication(self.main)
            .connectedScenes()
            .allObjects()
            .iter()
            .filter_map(|s| s.downcast::<UIWindowScene>().ok())
            .find_map(|s| s.keyWindow()?.rootViewController())
            .ok_or("no window to show it in")?;
        match root.presentedViewController() {
            Some(_) => Err("another sheet is open".into()),
            None => Ok(root),
        }
    }
}

impl System for Ipad {
    fn may_record(&self, ask: bool) -> Record {
        crate::sound::may_record(ask)
    }

    fn where_to_allow(&self) -> &'static str {
        "the iPad's Settings, Privacy & Security, Microphone"
    }

    /// The one input there is, under the name of what is plugged in.
    fn inputs(&self) -> Vec<DeviceEntry> {
        let mut all = reel_audio::list_inputs().unwrap_or_default();
        if let (Some(d), Some(name)) = (all.first_mut(), crate::sound::input_name()) {
            d.label = name;
        }
        all
    }

    fn pick_audio(&self) -> Result<(), String> {
        let front = self.front()?;
        let types: Vec<_> = UTType::typeWithFilenameExtension(&NSString::from_str("wav")).into_iter().collect();
        let picker = UIDocumentPickerViewController::initForOpeningContentTypes_asCopy(
            UIDocumentPickerViewController::alloc(self.main),
            &NSArray::from_retained_slice(&types),
            true,
        );
        picker.setAllowsMultipleSelection(true);
        picker.setDelegate(Some(ProtocolObject::from_ref(&*self.delegate)));
        front.presentViewController_animated_completion(&picker, true, None);
        Ok(())
    }

    fn picked(&self) -> Vec<PathBuf> {
        std::mem::take(&mut self.picked.borrow_mut())
    }

    fn share(&self, files: &[PathBuf]) -> Result<(), String> {
        let front = self.front()?;
        let view = front.view().ok_or("no window to show it in")?;
        let mut items: Vec<Retained<AnyObject>> = Vec::new();
        for file in files {
            let path = file.to_str().ok_or("the file name cannot be shared")?;
            items.push(NSURL::fileURLWithPath(&NSString::from_str(path)).into());
        }
        let items = NSArray::from_retained_slice(&items);
        // SAFETY: a file URL is an item the sheet takes.
        let sheet = unsafe {
            UIActivityViewController::initWithActivityItems_applicationActivities(
                UIActivityViewController::alloc(self.main),
                &items,
                None,
            )
        };
        // On an iPad the sheet is a popover, and UIKit stops the app if it has no anchor.
        if let Some(pop) = sheet.popoverPresentationController() {
            let b = view.bounds();
            let middle = CGPoint::new(b.size.width / 2.0, b.size.height / 2.0);
            pop.setSourceView(Some(&view));
            pop.setSourceRect(CGRect::new(middle, CGSize::new(1.0, 1.0)));
        }
        front.presentViewController_animated_completion(&sheet, true, None);
        Ok(())
    }
}
