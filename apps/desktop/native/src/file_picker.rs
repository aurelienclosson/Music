//! Native OS image file picker (Win32 `comdlg32::GetOpenFileNameW` / Linux `zenity`/`kdialog`)
//! and square JPEG encoder producing `data:image/jpeg;base64,...` for YouTube Music playlist cover
//! uploads without adding external crates.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use mizu::scene::ImageData;

const MAX_INPUT_BYTES: u64 = 12 * 1024 * 1024;
const UPLOAD_EDGE_PX: u32 = 800;
const PREVIEW_EDGE_PX: u32 = 160;

/// Encoded playlist cover ready for upload alongside its instant local modal preview bitmap.
#[derive(Debug)]
pub struct PickedCover {
    pub data_uri: String,
    pub preview: ImageData,
}

/// Opens a native OS image dialog and encodes the chosen image (returns `Ok(None)` if canceled).
pub fn pick_playlist_cover_blocking() -> Result<Option<PickedCover>, String> {
    let Some(path) = open_native_image_dialog()? else {
        return Ok(None);
    };
    load_and_encode_cover_file(&path).map(Some)
}

/// Loads an image file from disk (`<= 12 MiB`), crops square, resizes `<= 800px`, and encodes JPEG.
pub fn load_and_encode_cover_file(path: &Path) -> Result<PickedCover, String> {
    let meta = fs::metadata(path).map_err(|e| format!("failed to read cover file: {e}"))?;
    if meta.len() > MAX_INPUT_BYTES {
        return Err("image exceeds 12 MiB limit".to_owned());
    }
    let bytes = fs::read(path).map_err(|e| format!("failed to read cover bytes: {e}"))?;
    encode_cover_bytes(&bytes)
}

/// Decodes raw image bytes (`JPEG` / `PNG` / `WebP`), center-crops square, and produces both the
/// upload `data:image/jpeg;base64,...` payload and a `160x160` premultiplied BGRA preview.
pub fn encode_cover_bytes(bytes: &[u8]) -> Result<PickedCover, String> {
    if bytes.is_empty() || bytes.len() as u64 > MAX_INPUT_BYTES {
        return Err("invalid image payload size".to_owned());
    }
    let decoded = image::load_from_memory(bytes).map_err(|e| format!("unsupported image: {e}"))?;
    let (w, h) = (decoded.width(), decoded.height());
    if w == 0 || h == 0 {
        return Err("empty image dimensions".to_owned());
    }
    let side = w.min(h);
    let square = decoded.crop_imm((w - side) / 2, (h - side) / 2, side, side);

    let upload_img = if side > UPLOAD_EDGE_PX {
        square.resize_exact(UPLOAD_EDGE_PX, UPLOAD_EDGE_PX, FilterType::Triangle)
    } else {
        square.clone()
    };
    let mut jpeg_buf = Vec::with_capacity(64 * 1024);
    let rgb = upload_img.to_rgb8();
    let mut enc = JpegEncoder::new_with_quality(Cursor::new(&mut jpeg_buf), 88);
    enc.encode(
        rgb.as_raw(),
        rgb.width(),
        rgb.height(),
        image::ExtendedColorType::Rgb8,
    )
    .map_err(|e| format!("jpeg encode failed: {e}"))?;

    let preview_rgba = square
        .resize_exact(PREVIEW_EDGE_PX, PREVIEW_EDGE_PX, FilterType::Triangle)
        .to_rgba8();
    let preview = ImageData::from_rgba8_as_bgra_premul(
        preview_rgba.width(),
        preview_rgba.height(),
        preview_rgba.as_raw(),
    )
    .ok_or_else(|| "failed to build cover preview".to_owned())?;

    let b64 = encode_base64(&jpeg_buf);
    Ok(PickedCover {
        data_uri: format!("data:image/jpeg;base64,{b64}"),
        preview,
    })
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(target_os = "windows")]
fn open_native_image_dialog() -> Result<Option<std::path::PathBuf>, String> {
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt;

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: *mut c_void,
        h_instance: *mut c_void,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: *const c_void,
        lp_template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
    }

    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;

    let filter: Vec<u16> = "Images (*.jpg;*.jpeg;*.png;*.webp)\0*.jpg;*.jpeg;*.png;*.webp\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Playlist Cover\0".encode_utf16().collect();
    let mut file_buf = vec![0u16; 4096];

    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: std::ptr::null_mut(),
        h_instance: std::ptr::null_mut(),
        lpstr_filter: filter.as_ptr(),
        lpstr_custom_filter: std::ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: file_buf.as_mut_ptr(),
        n_max_file: file_buf.len() as u32,
        lpstr_file_title: std::ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: std::ptr::null(),
        lpstr_title: title.as_ptr(),
        flags: OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: std::ptr::null(),
        l_cust_data: 0,
        lpfn_hook: std::ptr::null(),
        lp_template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return Ok(None);
    }
    let len = file_buf.iter().position(|&c| c == 0).unwrap_or(0);
    if len == 0 {
        return Ok(None);
    }
    Ok(Some(std::path::PathBuf::from(OsString::from_wide(
        &file_buf[..len],
    ))))
}

#[cfg(target_os = "linux")]
fn open_native_image_dialog() -> Result<Option<std::path::PathBuf>, String> {
    use std::process::Command;

    let prefer_kde = std::env::var("XDG_CURRENT_DESKTOP")
        .map(|d| {
            let lower = d.to_ascii_lowercase();
            lower.contains("kde") || lower.contains("lxqt")
        })
        .unwrap_or(false);

    let candidates: &[(&str, &[&str])] = if prefer_kde {
        &[
            ("kdialog", &["--getopenfilename", ".", "*.jpg *.jpeg *.png *.webp|Images"]),
            ("zenity", &["--file-selection", "--file-filter=Images | *.jpg *.jpeg *.png *.webp"]),
            ("qarma", &["--file-selection", "--file-filter=Images | *.jpg *.jpeg *.png *.webp"]),
            ("yad", &["--file", "--file-filter=Images | *.jpg *.jpeg *.png *.webp"]),
        ]
    } else {
        &[
            ("zenity", &["--file-selection", "--file-filter=Images | *.jpg *.jpeg *.png *.webp"]),
            ("kdialog", &["--getopenfilename", ".", "*.jpg *.jpeg *.png *.webp|Images"]),
            ("qarma", &["--file-selection", "--file-filter=Images | *.jpg *.jpeg *.png *.webp"]),
            ("yad", &["--file", "--file-filter=Images | *.jpg *.jpeg *.png *.webp"]),
        ]
    };

    for &(program, args) in candidates {
        match Command::new(program).args(args).output() {
            Ok(out) => {
                if out.status.success() {
                    let p = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                    return Ok((!p.is_empty()).then(|| std::path::PathBuf::from(p)));
                }
                // Exit code 1 is standard user cancel in zenity/kdialog/qarma/yad.
                if out.status.code() == Some(1) {
                    return Ok(None);
                }
            }
            Err(_) => continue,
        }
    }
    Ok(None)
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn open_native_image_dialog() -> Result<Option<std::path::PathBuf>, String> {
    Ok(None)
}
