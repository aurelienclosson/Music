//! Pango 1.56 + FontConfig typography engine for Linux implementing [`mizu::layout::TextMeasurer`].
//!
//! Registers embedded static `Google Sans` TTF faces with FontConfig while inheriting the host's
//! full system font fallback chain (CJK, Japanese, Korean, emoji — zero tofu `▯`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{c_char, c_int, CString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use crate::geometry::{Rect, Size};
use crate::layout::TextMeasurer;
use crate::platform::linux::ffi;
use crate::platform::FontFaceData;
use crate::scene::{TextAlign, TextStyle, VerticalAlign};

const MAX_CACHED_DESCS: usize = 96;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct FontDescKey {
    family: String,
    weight: u16,
    size_tenths: u32,
}

struct OwnedFontDesc(*mut ffi::PangoFontDescription);

impl Drop for OwnedFontDesc {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ffi::pango_font_description_free(self.0);
            }
        }
    }
}

/// Pango + Cairo typography engine for text measurement and rendering on Linux.
pub struct PangoEngine {
    measure_surface: *mut ffi::CairoSurfaceT,
    measure_cr: *mut ffi::CairoT,
    descs: RefCell<HashMap<FontDescKey, OwnedFontDesc>>,
    registered_font_files: Vec<PathBuf>,
}

impl PangoEngine {
    /// Initializes FontConfig with `embedded_fonts` and creates an offscreen 1x1 Cairo context for
    /// exact Pango text measurements.
    pub fn new(embedded_fonts: &[FontFaceData]) -> Self {
        let registered_font_files = register_embedded_fonts(embedded_fonts);
        let measure_surface =
            unsafe { ffi::cairo_image_surface_create(ffi::CAIRO_FORMAT_ARGB32, 1, 1) };
        let measure_cr = unsafe { ffi::cairo_create(measure_surface) };
        Self {
            measure_surface,
            measure_cr,
            descs: RefCell::new(HashMap::with_capacity(32)),
            registered_font_files,
        }
    }

    fn font_desc(&self, style: &TextStyle) -> *const ffi::PangoFontDescription {
        let key = FontDescKey {
            family: style.family.clone(),
            weight: style.weight.numeric(),
            size_tenths: (style.size.max(4.0) * 10.0).round() as u32,
        };
        let mut cache = self.descs.borrow_mut();
        if let Some(entry) = cache.get(&key) {
            return entry.0;
        }
        if cache.len() >= MAX_CACHED_DESCS {
            cache.clear();
        }
        let desc = unsafe { ffi::pango_font_description_new() };
        let family_with_fallback = format!("{}, Noto Sans CJK JP, Noto Sans, Sans", style.family);
        if let Ok(c_fam) = CString::new(family_with_fallback) {
            unsafe {
                ffi::pango_font_description_set_family(desc, c_fam.as_ptr());
            }
        }
        unsafe {
            ffi::pango_font_description_set_weight(desc, c_int::from(style.weight.numeric()));
            ffi::pango_font_description_set_absolute_size(
                desc,
                f64::from(style.size.max(4.0)) * f64::from(ffi::PANGO_SCALE),
            );
        }
        cache.insert(key, OwnedFontDesc(desc));
        desc
    }

    /// Renders shaped UTF-8 `text` inside `rect` onto an active Cairo context `cr`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_text(
        &self,
        cr: *mut ffi::CairoT,
        rect: Rect,
        text: &str,
        style: &TextStyle,
        align: TextAlign,
        valign: VerticalAlign,
        max_lines: u16,
        ellipsis: bool,
    ) {
        if cr.is_null() || rect.is_empty() || text.is_empty() {
            return;
        }
        let layout = unsafe { ffi::pango_cairo_create_layout(cr) };
        if layout.is_null() {
            return;
        }
        let desc = self.font_desc(style);
        unsafe {
            ffi::pango_layout_set_font_description(layout, desc);
            ffi::pango_layout_set_text(layout, text.as_ptr() as *const c_char, text.len() as c_int);
            let pango_w = (rect.width.max(1.0) * ffi::PANGO_SCALE as f32).round() as c_int;
            ffi::pango_layout_set_width(layout, pango_w);
            ffi::pango_layout_set_wrap(layout, ffi::PANGO_WRAP_WORD_CHAR);
            // Negative height tells Pango the exact max line count (`-1` = single line).
            ffi::pango_layout_set_height(layout, -c_int::from(max_lines.max(1)));
            ffi::pango_layout_set_ellipsize(
                layout,
                if ellipsis {
                    ffi::PANGO_ELLIPSIZE_END
                } else {
                    ffi::PANGO_ELLIPSIZE_NONE
                },
            );
            let p_align = match align {
                TextAlign::Start => ffi::PANGO_ALIGN_LEFT,
                TextAlign::Center => ffi::PANGO_ALIGN_CENTER,
                TextAlign::End => ffi::PANGO_ALIGN_RIGHT,
            };
            ffi::pango_layout_set_alignment(layout, p_align);

            let mut px_w: c_int = 0;
            let mut px_h: c_int = 0;
            ffi::pango_layout_get_pixel_size(layout, &mut px_w, &mut px_h);

            let draw_y = match valign {
                VerticalAlign::Top => rect.y,
                VerticalAlign::Center => rect.y + (rect.height - px_h as f32) * 0.5,
                VerticalAlign::Bottom => rect.bottom() - px_h as f32,
            };

            let [r, g, b, a] = style.color.to_rgba_f32();
            ffi::cairo_save(cr);
            ffi::cairo_rectangle(
                cr,
                f64::from(rect.x),
                f64::from(rect.y),
                f64::from(rect.width),
                f64::from(rect.height),
            );
            ffi::cairo_clip(cr);
            ffi::cairo_set_source_rgba(cr, f64::from(r), f64::from(g), f64::from(b), f64::from(a));
            ffi::cairo_move_to(cr, f64::from(rect.x), f64::from(draw_y));
            ffi::pango_cairo_show_layout(cr, layout);
            ffi::cairo_restore(cr);
            ffi::g_object_unref(layout as ffi::gpointer);
        }
    }
}

impl TextMeasurer for PangoEngine {
    fn measure(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: Option<f32>,
        max_lines: u16,
    ) -> Size {
        if text.is_empty() {
            return Size::new(0.0, style.line_height.max(style.size * 1.25));
        }
        let layout = unsafe { ffi::pango_cairo_create_layout(self.measure_cr) };
        if layout.is_null() {
            return Size::new(
                text.chars().count() as f32 * style.size * 0.58,
                style.size * 1.25,
            );
        }
        let desc = self.font_desc(style);
        let mut px_w: c_int = 0;
        let mut px_h: c_int = 0;
        unsafe {
            ffi::pango_layout_set_font_description(layout, desc);
            ffi::pango_layout_set_text(layout, text.as_ptr() as *const c_char, text.len() as c_int);
            if let Some(mw) = max_width.filter(|w| w.is_finite() && *w > 0.0) {
                ffi::pango_layout_set_width(
                    layout,
                    (mw * ffi::PANGO_SCALE as f32).round() as c_int,
                );
                ffi::pango_layout_set_wrap(layout, ffi::PANGO_WRAP_WORD_CHAR);
            } else {
                ffi::pango_layout_set_width(layout, -1);
            }
            ffi::pango_layout_set_height(layout, -c_int::from(max_lines.max(1)));
            ffi::pango_layout_get_pixel_size(layout, &mut px_w, &mut px_h);
            ffi::g_object_unref(layout as ffi::gpointer);
        }
        Size::new(px_w.max(0) as f32, px_h.max(1) as f32)
    }
}

impl Drop for PangoEngine {
    fn drop(&mut self) {
        self.descs.borrow_mut().clear();
        unsafe {
            if !self.measure_cr.is_null() {
                ffi::cairo_destroy(self.measure_cr);
            }
            if !self.measure_surface.is_null() {
                ffi::cairo_surface_destroy(self.measure_surface);
            }
        }
        let _ = &self.registered_font_files;
    }
}

/// Materializes embedded static TTF slices once into a private per-user runtime font cache and
/// registers them with FontConfig (`FcConfigAppFontAddFile`).
fn register_embedded_fonts(embedded_fonts: &[FontFaceData]) -> Vec<PathBuf> {
    if embedded_fonts.is_empty() {
        return Vec::new();
    }
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("mizu_fonts");
    if fs::create_dir_all(&dir).is_err() {
        return Vec::new();
    }

    unsafe {
        ffi::FcInit();
    }
    let cfg = unsafe { ffi::FcConfigGetCurrent() };
    let mut paths = Vec::new();

    for (idx, face) in embedded_fonts.iter().enumerate() {
        if face.bytes.is_empty() {
            continue;
        }
        let safe_fam: String = face
            .family
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        let path = dir.join(format!("{safe_fam}_{}_{idx}.ttf", face.weight));
        let needs_write = fs::metadata(&path)
            .map(|m| m.len() != face.bytes.len() as u64)
            .unwrap_or(true);
        if needs_write && fs::write(&path, face.bytes).is_err() {
            continue;
        }
        if !cfg.is_null() {
            if let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) {
                unsafe {
                    ffi::FcConfigAppFontAddFile(cfg, c_path.as_ptr() as *const u8);
                }
            }
        }
        paths.push(path);
    }
    paths
}
