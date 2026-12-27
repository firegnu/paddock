use objc2::{
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, ns_string};

pub struct Activity(Retained<ProtocolObject<dyn NSObjectProtocol>>);

pub fn begin() -> Activity {
    Activity(
        NSProcessInfo::processInfo().beginActivityWithOptions_reason(
            NSActivityOptions::IdleSystemSleepDisabled,
            ns_string!("paddock: local agents are working"),
        ),
    )
}

impl Drop for Activity {
    fn drop(&mut self) {
        // SAFETY: the token came from beginActivity above and is ended exactly once.
        unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
    }
}
