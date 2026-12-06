//! Optional MNN channel backend.
//!
//! The upstream plugin loads `libmnn_jni.so` at runtime through
//! `xime_channel_load` / `xime_channel_predict`; a missing shim or model must
//! be a soft failure (the translator falls back to the Gaussian geometry
//! kernel). This module mirrors that contract without a link-time MNN
//! dependency.

#[cfg(unix)]
mod platform {
    use std::ffi::{CString, c_char, c_int, c_void};

    type LoadFn = unsafe extern "C" fn(*const c_char) -> c_int;
    type PredictFn = unsafe extern "C" fn(*const f32, c_int, *mut f32, c_int) -> c_int;

    pub struct ChannelModel {
        handle: *mut c_void,
        predict: PredictFn,
    }

    // The function pointers and dlopen handle are only used under a Mutex.
    unsafe impl Send for ChannelModel {}
    unsafe impl Sync for ChannelModel {}

    impl ChannelModel {
        pub fn open(model_path: &str) -> Option<Self> {
            Self::open_with_library("libmnn_jni.so", model_path)
        }

        pub fn open_with_library(library: &str, model_path: &str) -> Option<Self> {
            let lib = CString::new(library).ok()?;
            let handle = unsafe { libc::dlopen(lib.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
            if handle.is_null() {
                return None;
            }
            let load_sym = unsafe { libc::dlsym(handle, c"xime_channel_load".as_ptr()) };
            let predict_sym = unsafe { libc::dlsym(handle, c"xime_channel_predict".as_ptr()) };
            if load_sym.is_null() || predict_sym.is_null() {
                unsafe { libc::dlclose(handle) };
                return None;
            }
            let load: LoadFn = unsafe { std::mem::transmute(load_sym) };
            let predict: PredictFn = unsafe { std::mem::transmute(predict_sym) };
            let path = CString::new(model_path).ok()?;
            if unsafe { load(path.as_ptr()) } != 1 {
                unsafe { libc::dlclose(handle) };
                return None;
            }
            Some(Self { handle, predict })
        }

        pub fn predict(&self, taps: &[f32]) -> Option<Vec<f32>> {
            if taps.is_empty() || !taps.len().is_multiple_of(28) {
                return None;
            }
            let count = taps.len() / 28;
            let mut probs = vec![0.0f32; count * 26];
            let result = unsafe {
                (self.predict)(
                    taps.as_ptr(),
                    count as c_int,
                    probs.as_mut_ptr(),
                    probs.len() as c_int,
                )
            };
            (result == 1).then_some(probs)
        }

        pub fn is_loaded(&self) -> bool {
            true
        }
    }

    impl Drop for ChannelModel {
        fn drop(&mut self) {
            unsafe { libc::dlclose(self.handle) };
        }
    }
}

#[cfg(unix)]
pub use platform::ChannelModel;

/// Probe whether the runtime MNN shim and model can be loaded.
pub fn probe(model_path: &str) -> bool {
    ChannelModel::open(model_path).is_some()
}

#[cfg(not(unix))]
pub struct ChannelModel;

#[cfg(not(unix))]
impl ChannelModel {
    pub fn open(_model_path: &str) -> Option<Self> {
        None
    }

    pub fn predict(&self, _taps: &[f32]) -> Option<Vec<f32>> {
        None
    }

    pub fn is_loaded(&self) -> bool {
        false
    }
}
