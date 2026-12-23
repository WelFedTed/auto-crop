// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 Auto Crop contributors

//! Windows glue for crash reports (B26): the Windows version and graphics card from the registry,
//! the call stack as module + offset (the app ships without its PDB; offsets are looked up in the
//! kept PDB of the release), the unhandled-exception filter that catches native crashes, and the
//! one HTTPS request, through WinHTTP (part of Windows; no HTTP or TLS crate in the tree).
#![allow(unsafe_code)]

use crate::Frame;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows_sys::Win32::System::Diagnostics::Debug::{
    EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS, LPTOP_LEVEL_EXCEPTION_FILTER,
    RtlCaptureStackBackTrace, SetUnhandledExceptionFilter,
};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows_sys::Win32::System::Registry::{HKEY, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A string value under `HKEY_LOCAL_MACHINE`.
fn reg_string(sub: &str, value: &str) -> Option<String> {
    let (sub_w, value_w) = (wide(sub), wide(value));
    let mut buf = vec![0u16; 512];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: both names are NUL-terminated UTF-16; `buf` holds `bytes` bytes and RegGetValueW
    // writes at most that many (it returns an error instead when the value is larger).
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE as HKEY,
            sub_w.as_ptr(),
            value_w.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if rc != 0 {
        return None;
    }
    let n = (bytes as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..n]);
    let s = s.trim_end_matches('\0').trim().to_owned();
    (!s.is_empty()).then_some(s)
}

/// `Windows 11 (26300)`.
pub(crate) fn os_name() -> String {
    let build = reg_string(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .and_then(|b| b.parse::<u32>().ok());
    match build {
        Some(b) if b >= 22000 => format!("Windows 11 ({b})"),
        Some(b) if b >= 10240 => format!("Windows 10 ({b})"),
        Some(b) => format!("Windows ({b})"),
        None => "Windows".to_owned(),
    }
}

/// The display adapter and its driver version, from the display class key (no WMI, no COM):
/// the first one that is not Microsoft's basic or remote display driver.
pub(crate) fn gpu_name() -> Option<String> {
    let mut found = Vec::new();
    for i in 0..10 {
        let sub = format!(
            r"SYSTEM\CurrentControlSet\Control\Class\{{4d36e968-e325-11ce-bfc1-08002be10318}}\{i:04}"
        );
        if let Some(desc) = reg_string(&sub, "DriverDesc") {
            let ver = reg_string(&sub, "DriverVersion");
            found.push(match ver {
                Some(v) => format!("{desc}, {v}"),
                None => desc,
            });
        }
    }
    found
        .iter()
        .find(|g| !g.starts_with("Microsoft"))
        .or(found.first())
        .cloned()
}

/// The module that holds `addr`, and `addr` minus its load address.
fn module_frame(addr: usize) -> Option<Frame> {
    if addr == 0 {
        return None;
    }
    let mut h: HMODULE = null_mut();
    // SAFETY: FROM_ADDRESS reads `lpmodulename` as an address, not a string; UNCHANGED_REFCOUNT
    // takes no reference, so nothing has to be released.
    let ok = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            addr as *const u16,
            &mut h,
        )
    };
    if ok == 0 || h.is_null() {
        return None;
    }
    let mut buf = [0u16; 520];
    // SAFETY: `buf` holds `buf.len()` UTF-16 units; the call writes at most that many.
    let n = unsafe { GetModuleFileNameW(h, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    let path = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
    // The file name only: the folder could name the user.
    let module = path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_owned();
    if module.is_empty() {
        return None;
    }
    Some(Frame::Module {
        module,
        offset: (addr - h as usize) as u64,
    })
}

/// The calling thread's stack (return addresses), innermost first.
pub(crate) fn stack_here() -> Vec<Frame> {
    let mut addrs = [null_mut::<c_void>(); 62];
    let len = addrs.len() as u32;
    // SAFETY: `addrs` holds 62 entries and at most 62 are requested.
    let n = unsafe { RtlCaptureStackBackTrace(1, len, addrs.as_mut_ptr(), null_mut()) };
    addrs[..usize::from(n)]
        .iter()
        // A return address points after the call: one back is inside the calling instruction.
        .filter_map(|a| module_frame((*a as usize).saturating_sub(1)))
        .collect()
}

static PREVIOUS: AtomicUsize = AtomicUsize::new(0);
static INSTALLED: AtomicBool = AtomicBool::new(false);
static IN_FILTER: AtomicBool = AtomicBool::new(false);

pub(crate) fn install_native_handler() {
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    // SAFETY: `filter` has the signature the API expects and lives for the whole process.
    let prev = unsafe { SetUnhandledExceptionFilter(Some(filter)) };
    if let Some(p) = prev {
        PREVIOUS.store(p as usize, Ordering::SeqCst);
    }
}

/// Runs when no handler took an exception: the process is about to end. Saves a report (if the
/// setting is on) and then lets Windows carry on as it would have (the previous filter, then WER).
///
/// # Safety
/// Called by Windows only, with the exception's records (or null).
unsafe extern "system" fn filter(ep: *const EXCEPTION_POINTERS) -> i32 {
    if !ep.is_null() && !IN_FILTER.swap(true, Ordering::SeqCst) {
        // SAFETY: Windows passes valid exception and context records to the filter.
        let (code, addr) = unsafe {
            let rec = (*ep).ExceptionRecord;
            if rec.is_null() {
                (0, 0)
            } else {
                (
                    (*rec).ExceptionCode as u32,
                    (*rec).ExceptionAddress as usize,
                )
            }
        };
        let mut frames: Vec<Frame> = module_frame(addr).into_iter().collect();
        #[cfg(target_arch = "x86_64")]
        {
            // SAFETY: as above; `walk` only reads the stack inside this thread's own limits.
            let ctx = unsafe { (*ep).ContextRecord };
            if !ctx.is_null() {
                // SAFETY: the context record of this thread's exception, as `walk` requires.
                unsafe { walk(ctx, &mut frames) };
            }
        }
        crate::on_native(code, frames);
    }
    let prev = PREVIOUS.load(Ordering::SeqCst);
    if prev != 0 {
        // SAFETY: the value came from SetUnhandledExceptionFilter and is that filter's address.
        let f: LPTOP_LEVEL_EXCEPTION_FILTER = unsafe { std::mem::transmute(prev) };
        if let Some(f) = f {
            // SAFETY: the previous filter, called the way Windows would have called it.
            return unsafe { f(ep) };
        }
    }
    EXCEPTION_CONTINUE_SEARCH
}

/// Unwinds the crashed thread's stack from its context (x64 unwind data), adding the callers of the
/// faulting function.
///
/// # Safety
/// `ctx` must be the context record of an exception on the current thread.
#[cfg(target_arch = "x86_64")]
unsafe fn walk(
    ctx: *const windows_sys::Win32::System::Diagnostics::Debug::CONTEXT,
    out: &mut Vec<Frame>,
) {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        RtlLookupFunctionEntry, RtlVirtualUnwind, UNW_FLAG_NHANDLER,
    };
    use windows_sys::Win32::System::Threading::GetCurrentThreadStackLimits;
    let (mut low, mut high) = (0usize, 0usize);
    // SAFETY: two valid out-pointers.
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    // SAFETY: the caller passes a valid context; a copy is unwound, the original is untouched.
    let mut c = unsafe { *ctx };
    while out.len() < crate::report::MAX_FRAMES {
        let pc = c.Rip;
        if pc == 0 {
            break;
        }
        let mut base = 0u64;
        // SAFETY: a plain lookup in the loaded modules' unwind tables.
        let f = unsafe { RtlLookupFunctionEntry(pc, &mut base, null_mut()) };
        let rsp = c.Rsp as usize;
        if f.is_null() {
            // A leaf function: the return address is at the top of the stack.
            if rsp < low || rsp + 8 > high || !rsp.is_multiple_of(8) {
                break;
            }
            // SAFETY: `rsp` is inside this thread's committed stack range, aligned.
            c.Rip = unsafe { *(rsp as *const u64) };
            c.Rsp += 8;
        } else {
            let mut data = null_mut();
            let mut frame = 0u64;
            // SAFETY: `f` and `base` came from RtlLookupFunctionEntry for `pc`; `c` is a valid
            // context of this thread.
            unsafe {
                RtlVirtualUnwind(
                    UNW_FLAG_NHANDLER,
                    base,
                    pc,
                    f,
                    &mut c,
                    &mut data,
                    &mut frame,
                    null_mut(),
                )
            };
        }
        let rsp = c.Rsp as usize;
        if c.Rip == 0 || rsp < low || rsp > high {
            break;
        }
        match module_frame((c.Rip as usize).saturating_sub(1)) {
            Some(fr) => out.push(fr),
            None => break,
        }
    }
}

/// Closes a WinHTTP handle when dropped.
struct H(*mut c_void);
impl Drop for H {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a handle WinHTTP returned and nothing else closes.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// One HTTPS POST of a JSON body. The HTTP status and the answer's body (at most 64 KB), or
/// `None` when there was no answer (no connection, a timeout, a certificate error).
pub(crate) fn post(host: &str, path: &str, body: &[u8]) -> Option<(u16, Vec<u8>)> {
    let agent = wide(concat!("AutoCrop/", env!("CARGO_PKG_VERSION")));
    let host_w = wide(host);
    let path_w = wide(path);
    let verb = wide("POST");
    let headers = wide("Content-Type: application/json\r\n");
    let len = u32::try_from(body.len()).ok()?;
    // SAFETY: every string is NUL-terminated UTF-16 that outlives the calls; handles are checked
    // and closed by `H` in reverse order of opening.
    unsafe {
        let session = H(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ));
        if session.0.is_null() {
            return None;
        }
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 15_000);
        let conn = H(WinHttpConnect(
            session.0,
            host_w.as_ptr(),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        if conn.0.is_null() {
            return None;
        }
        let req = H(WinHttpOpenRequest(
            conn.0,
            verb.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return None;
        }
        if WinHttpSendRequest(
            req.0,
            headers.as_ptr(),
            u32::MAX, // NUL-terminated
            body.as_ptr().cast(),
            len,
            len,
            0,
        ) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return None;
        }
        let mut status = 0u32;
        let mut size = 4u32;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ) == 0
        {
            return None;
        }
        let mut answer = Vec::new();
        let mut buf = [0u8; 4096];
        while answer.len() < 64 * 1024 {
            let mut read = 0u32;
            if WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read) == 0
                || read == 0
            {
                break;
            }
            answer.extend_from_slice(&buf[..read as usize]);
        }
        Some((u16::try_from(status).unwrap_or(0), answer))
    }
}

/// A write to address 0, the way faulty native code crashes (for testing the filter).
pub(crate) fn crash_natively_now() -> ! {
    // SAFETY: none; this is the point. Only reached when a test crash is asked for.
    unsafe { std::ptr::write_volatile(std::ptr::null_mut::<u32>(), 0xdead) };
    std::process::abort()
}
