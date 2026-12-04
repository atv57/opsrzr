use std::ffi::c_void;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Register_Notification, CM_NOTIFY_ACTION, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
    CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CR_SUCCESS, HCMNOTIFICATION,
};

const GUID_DEVINTERFACE_HID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);

// falls back to checking every couple of seconds if windows won't give us notifications
pub fn watch() -> Receiver<()> {
    let (tx, rx) = channel();
    if !register(tx.clone()) {
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(2));
            if tx.send(()).is_err() {
                break;
            }
        });
    }
    rx
}

fn register(tx: Sender<()>) -> bool {
    let context = Box::into_raw(Box::new(tx));
    unsafe {
        let mut filter: CM_NOTIFY_FILTER = std::mem::zeroed();
        filter.cbSize = std::mem::size_of::<CM_NOTIFY_FILTER>() as u32;
        filter.FilterType = CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE;
        filter.u.DeviceInterface.ClassGuid = GUID_DEVINTERFACE_HID;
        let mut handle: HCMNOTIFICATION = std::mem::zeroed();
        let ok = CM_Register_Notification(&filter, context as *const c_void, Some(on_change), &mut handle) == CR_SUCCESS;
        if !ok {
            drop(Box::from_raw(context));
        }
        ok
    }
}

unsafe extern "system" fn on_change(
    _: HCMNOTIFICATION,
    context: *const c_void,
    _: CM_NOTIFY_ACTION,
    data: *const CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    if data.is_null() || context.is_null() {
        return 0;
    }
    let link = (*data).u.DeviceInterface.SymbolicLink.as_ptr();
    let mut name = Vec::new();
    for i in 0..512 {
        let c = *link.add(i);
        if c == 0 {
            break;
        }
        name.push(c);
    }
    if String::from_utf16_lossy(&name).to_ascii_lowercase().contains("vid_1532") {
        let _ = (*(context as *const Sender<()>)).send(());
    }
    0
}
