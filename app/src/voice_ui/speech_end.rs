//! A short utterance can start and end between sidebar ticks. Keep its completion
//! until the next tick, so the mic doesn't wait forever for isSpeaking to go true.
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_avf_audio::{AVSpeechSynthesizer, AVSpeechSynthesizerDelegate, AVSpeechUtterance};
use std::{
    ptr,
    sync::atomic::{AtomicPtr, Ordering::Relaxed},
};

define_class!(
    // SAFETY: NSObject has no subclassing requirements. The only state is atomic.
    #[unsafe(super(NSObject))]
    #[name = "PaddockSpeechEnd"]
    #[ivars = AtomicPtr<AVSpeechUtterance>]
    pub(super) struct SpeechEnd;

    unsafe impl NSObjectProtocol for SpeechEnd {}

    // SAFETY: signature as declared by AVSpeechSynthesizerDelegate.
    unsafe impl AVSpeechSynthesizerDelegate for SpeechEnd {
        #[unsafe(method(speechSynthesizer:didFinishSpeechUtterance:))]
        fn finished(&self, _: &AVSpeechSynthesizer, utterance: &AVSpeechUtterance) {
            self.complete(utterance);
        }

        #[unsafe(method(speechSynthesizer:didCancelSpeechUtterance:))]
        fn cancelled(&self, _: &AVSpeechSynthesizer, utterance: &AVSpeechUtterance) {
            self.complete(utterance);
        }
    }
);

impl SpeechEnd {
    fn complete(&self, utterance: &AVSpeechUtterance) {
        // Identity only, never dereferenced. Ignore late callbacks for earlier speech.
        let _ = self.ivars().compare_exchange(
            ptr::from_ref(utterance).cast_mut(),
            ptr::null_mut(),
            Relaxed,
            Relaxed,
        );
    }

    pub fn observe(synth: &AVSpeechSynthesizer) -> Retained<Self> {
        let this = Self::alloc().set_ivars(AtomicPtr::default());
        // SAFETY: NSObject's init. Mac retains the delegate beside the synthesizer.
        unsafe {
            let delegate: Retained<Self> = msg_send![super(this), init];
            synth.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            delegate
        }
    }

    pub fn watch(&self, utterance: &AVSpeechUtterance) {
        self.ivars()
            .store(ptr::from_ref(utterance).cast_mut(), Relaxed);
    }

    pub fn done(&self) -> bool {
        self.ivars().load(Relaxed).is_null()
    }
}

#[test]
fn delegate_handles_both_natural_completion_and_cancellation() {
    let this = SpeechEnd::alloc().set_ivars(AtomicPtr::default());
    // SAFETY: initialize just the delegate, without creating a synthesizer.
    let delegate: Retained<SpeechEnd> = unsafe { msg_send![super(this), init] };
    assert!(delegate.respondsToSelector(objc2::sel!(speechSynthesizer:didFinishSpeechUtterance:)));
    assert!(delegate.respondsToSelector(objc2::sel!(speechSynthesizer:didCancelSpeechUtterance:)));
}
