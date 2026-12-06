//! Redireciona o log do FFmpeg para o `tracing`, com as credenciais removidas.

use std::ffi::{CStr, c_char, c_int, c_void};

use ffmpeg_next::ffi::{
    AV_LOG_ERROR, AV_LOG_WARNING, av_log_format_line2, av_log_set_callback, va_list,
};

unsafe extern "C" fn callback(ptr: *mut c_void, level: c_int, fmt: *const c_char, vl: va_list) {
    if level > AV_LOG_WARNING as c_int {
        return;
    }
    let mut buf = [0 as c_char; 1024];
    let mut prefix: c_int = 1;
    let n = unsafe {
        av_log_format_line2(
            ptr,
            level,
            fmt,
            vl,
            buf.as_mut_ptr(),
            buf.len() as c_int,
            &mut prefix,
        )
    };
    if n <= 0 {
        return;
    }
    let line = unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy();
    let line = nvr_api::redact(line.trim_end());
    if level <= AV_LOG_ERROR as c_int {
        tracing::warn!(target: "ffmpeg", "{line}");
    } else {
        tracing::debug!(target: "ffmpeg", "{line}");
    }
}

pub(crate) fn install() {
    unsafe { av_log_set_callback(Some(callback)) };
}
