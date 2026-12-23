// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

//! The OS glue: system facts, the call stack, the native crash handler, and the one HTTPS request.
//! Windows only (B23); elsewhere nothing is caught natively and nothing is sent.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::*;

#[cfg(not(windows))]
mod other {
    use crate::Frame;

    pub(crate) fn os_name() -> String {
        std::env::consts::OS.to_owned()
    }
    pub(crate) fn gpu_name() -> Option<String> {
        None
    }
    pub(crate) fn stack_here() -> Vec<Frame> {
        Vec::new()
    }
    pub(crate) fn install_native_handler() {}
    pub(crate) fn post(_host: &str, _path: &str, _body: &[u8]) -> Option<(u16, Vec<u8>)> {
        None
    }
    pub(crate) fn crash_natively_now() -> ! {
        std::process::abort()
    }
}
#[cfg(not(windows))]
pub(crate) use other::*;
