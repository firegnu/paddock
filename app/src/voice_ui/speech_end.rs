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
            // Identity only, never dereferenced. Ignore late callbacks for earlier speech.
            let _ = self.ivars().compare_exchange(
                ptr::from_ref(utterance).cast_mut(), ptr::null_mut(), Relaxed, Relaxed,
            );
        }
    }
);

impl SpeechEnd {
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
