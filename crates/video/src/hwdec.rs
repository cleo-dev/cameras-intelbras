//! Decodificação por hardware (D3D11VA) via FFI, que o ffmpeg-next não expõe.

use std::ptr;
use std::sync::OnceLock;

use ffmpeg_next::ffi::{
    AVBufferRef, AVCodecContext, AVColorRange, AVColorSpace, AVHWDeviceType, AVPixelFormat,
    av_buffer_ref, av_hwdevice_ctx_create, av_hwframe_transfer_data, avcodec_default_get_format,
};
use ffmpeg_next::format::Pixel;
use ffmpeg_next::frame;

/// Dispositivo D3D11 compartilhado entre todos os decodificadores.
struct SharedDevice(*mut AVBufferRef);
// SAFETY: AVBufferRef é só lido (av_buffer_ref é thread-safe); nunca liberado.
unsafe impl Send for SharedDevice {}
unsafe impl Sync for SharedDevice {}

static DEVICE: OnceLock<Option<SharedDevice>> = OnceLock::new();

fn device() -> Option<*mut AVBufferRef> {
    DEVICE
        .get_or_init(|| {
            let mut ctx: *mut AVBufferRef = ptr::null_mut();
            let r = unsafe {
                av_hwdevice_ctx_create(
                    &mut ctx,
                    AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA,
                    ptr::null(),
                    ptr::null_mut(),
                    0,
                )
            };
            if r < 0 || ctx.is_null() {
                tracing::warn!(
                    "D3D11VA indisponível (erro {r}); usando decodificação por software"
                );
                None
            } else {
                tracing::info!("D3D11VA inicializado");
                Some(SharedDevice(ctx))
            }
        })
        .as_ref()
        .map(|d| d.0)
}

unsafe extern "C" fn get_format(
    ctx: *mut AVCodecContext,
    fmts: *const AVPixelFormat,
) -> AVPixelFormat {
    unsafe {
        let mut p = fmts;
        while *p != AVPixelFormat::AV_PIX_FMT_NONE {
            if *p == AVPixelFormat::AV_PIX_FMT_D3D11 {
                return *p;
            }
            p = p.add(1);
        }
        avcodec_default_get_format(ctx, fmts)
    }
}

/// Liga o D3D11VA no contexto antes de abrir o decodificador.
/// Devolve false se o dispositivo não existir (o decodificador seguirá em software).
///
/// # Safety
/// `ctx` deve ser um AVCodecContext válido ainda não aberto.
pub(crate) unsafe fn enable(ctx: *mut AVCodecContext) -> bool {
    let Some(dev) = device() else { return false };
    unsafe {
        let r = av_buffer_ref(dev);
        if r.is_null() {
            return false;
        }
        (*ctx).hw_device_ctx = r;
        (*ctx).get_format = Some(get_format);
    }
    true
}

pub(crate) fn is_hw_frame(f: &frame::Video) -> bool {
    unsafe { (*f.as_ptr()).format == AVPixelFormat::AV_PIX_FMT_D3D11 as i32 }
}

/// Copia um quadro da GPU para a memória do sistema (normalmente NV12).
pub(crate) fn download(
    src: &frame::Video,
    dst: &mut frame::Video,
) -> Result<(), ffmpeg_next::Error> {
    let r = unsafe { av_hwframe_transfer_data(dst.as_mut_ptr(), src.as_ptr(), 0) };
    if r < 0 {
        return Err(ffmpeg_next::Error::from(r));
    }
    unsafe {
        // O transfer não copia os metadados de cor.
        (*dst.as_mut_ptr()).color_range = (*src.as_ptr()).color_range;
        (*dst.as_mut_ptr()).colorspace = (*src.as_ptr()).colorspace;
    }
    Ok(())
}

pub(crate) fn color_info(f: &frame::Video) -> (bool, bool) {
    let (range, space) = unsafe { ((*f.as_ptr()).color_range, (*f.as_ptr()).colorspace) };
    let full = range == AVColorRange::AVCOL_RANGE_JPEG
        || matches!(
            f.format(),
            Pixel::YUVJ420P | Pixel::YUVJ422P | Pixel::YUVJ444P
        );
    let bt709 = match space {
        AVColorSpace::AVCOL_SPC_BT709 => true,
        AVColorSpace::AVCOL_SPC_BT470BG | AVColorSpace::AVCOL_SPC_SMPTE170M => false,
        _ => f.height() >= 720,
    };
    (full, bt709)
}

/// Copia os planos para buffers compactados em NV12.
/// Aceita NV12 (saída do D3D11VA) e YUV420P/YUVJ420P (saída típica em software).
pub(crate) fn to_nv12_planes(f: &frame::Video) -> Option<(Vec<u8>, Vec<u8>)> {
    let (w, h) = (f.width() as usize, f.height() as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let copy_plane = |idx: usize, row_bytes: usize, rows: usize| {
        let stride = f.stride(idx);
        let data = f.data(idx);
        let mut out = Vec::with_capacity(row_bytes * rows);
        for r in 0..rows {
            out.extend_from_slice(&data[r * stride..r * stride + row_bytes]);
        }
        out
    };
    match f.format() {
        Pixel::NV12 => Some((copy_plane(0, w, h), copy_plane(1, cw * 2, ch))),
        Pixel::YUV420P | Pixel::YUVJ420P => {
            let y = copy_plane(0, w, h);
            let u = copy_plane(1, cw, ch);
            let v = copy_plane(2, cw, ch);
            let mut uv = Vec::with_capacity(cw * ch * 2);
            for (a, b) in u.iter().zip(&v) {
                uv.push(*a);
                uv.push(*b);
            }
            Some((y, uv))
        }
        _ => None,
    }
}
