//! DirectWrite typography engine (`IDWriteFactory5`) with zero-copy `.rdata` embedded static
//! fonts (`Google Sans`), Windows system font fallback (zero-tofu CJK/Japanese/emoji), and a
//! bounded LRU cache of `IDWriteTextFormat` + `IDWriteTextLayout` objects for zero per-frame
//! text layout allocations on static labels.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;

use windows::core::{implement, IUnknown, Interface, HSTRING, PCWSTR};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory5, IDWriteFontCollection,
    IDWriteFontCollection1, IDWriteFontFallback, IDWriteFontFileLoader,
    IDWriteInMemoryFontFileLoader, IDWriteInlineObject, IDWriteTextFormat, IDWriteTextFormat1,
    IDWriteTextLayout, IDWriteTextLayout2, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_FAR, DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_EMERGENCY_BREAK,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};

use crate::geometry::Size;
use crate::layout::TextMeasurer;
use crate::platform::{BackendError, FontFaceData};
use crate::scene::{TextAlign, TextStyle, VerticalAlign};

const MAX_CACHED_FORMATS: usize = 64;
const MAX_CACHED_LAYOUTS: usize = 96;

/// Zero-sized COM `IUnknown` owner passed to `CreateInMemoryFontFileReference` so DirectWrite
/// references embedded `'static` `.rdata` font slices in-place instead of duplicating ~8 MiB onto
/// the heap.
#[implement]
struct StaticFontDataOwner;

fn detect_user_locale() -> HSTRING {
    let mut buf = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(&mut buf) };
    if len > 1 && (len as usize) <= buf.len() {
        HSTRING::from_wide(&buf[..(len as usize - 1)])
    } else {
        HSTRING::from("en-US")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct FormatKey {
    family: String,
    weight: u16,
    size_tenths: u32,
    align: TextAlign,
    valign: VerticalAlign,
    single_line: bool,
    ellipsis: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct LayoutKey {
    format: FormatKey,
    width_q: u32,
    height_q: u32,
    text: String,
}

struct CachedLayout {
    layout: IDWriteTextLayout,
    last_used: u64,
}

struct LayoutLru {
    entries: HashMap<LayoutKey, CachedLayout>,
    clock: u64,
}

impl LayoutLru {
    fn new() -> Self {
        Self {
            entries: HashMap::with_capacity(MAX_CACHED_LAYOUTS),
            clock: 0,
        }
    }

    fn get(&mut self, key: &LayoutKey) -> Option<IDWriteTextLayout> {
        self.clock = self.clock.wrapping_add(1);
        let tick = self.clock;
        if let Some(entry) = self.entries.get_mut(key) {
            entry.last_used = tick;
            Some(entry.layout.clone())
        } else {
            None
        }
    }

    fn insert(&mut self, key: LayoutKey, layout: IDWriteTextLayout) {
        self.clock = self.clock.wrapping_add(1);
        if self.entries.len() >= MAX_CACHED_LAYOUTS && !self.entries.contains_key(&key) {
            if let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.last_used)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&oldest_key);
            }
        }
        self.entries.insert(
            key,
            CachedLayout {
                layout,
                last_used: self.clock,
            },
        );
    }

    fn clear(&mut self) {
        self.entries.clear();
    }
}

/// DirectWrite text layout and measurement engine retaining in-memory embedded font faces and
/// bounded LRU format/layout caches.
pub struct DWriteEngine {
    factory: IDWriteFactory5,
    font_collection: Option<IDWriteFontCollection>,
    system_fallback: Option<IDWriteFontFallback>,
    locale: HSTRING,
    in_memory_loader: Option<IDWriteInMemoryFontFileLoader>,
    formats: RefCell<HashMap<FormatKey, (IDWriteTextFormat, Option<IDWriteInlineObject>)>>,
    layouts: RefCell<LayoutLru>,
}

impl DWriteEngine {
    /// Initializes DirectWrite and registers `embedded_fonts` alongside Windows system fonts
    /// so Latin renders in `Google Sans` while CJK, Japanese, Korean, and emoji fall back cleanly.
    pub fn new(embedded_fonts: &[FontFaceData]) -> Result<Self, BackendError> {
        let base_factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
            .map_err(|e| BackendError::new(format!("DWriteCreateFactory failed: {e}")))?;
        let factory: IDWriteFactory5 = base_factory
            .cast()
            .map_err(|e| BackendError::new(format!("IDWriteFactory5 unavailable: {e}")))?;

        let system_fallback = unsafe { factory.GetSystemFontFallback() }.ok();
        let (font_collection, loader) = build_merged_font_collection(&factory, embedded_fonts);

        Ok(Self {
            factory,
            font_collection,
            system_fallback,
            locale: detect_user_locale(),
            in_memory_loader: loader,
            formats: RefCell::new(HashMap::new()),
            layouts: RefCell::new(LayoutLru::new()),
        })
    }

    fn make_format_key(
        style: &TextStyle,
        align: TextAlign,
        valign: VerticalAlign,
        max_lines: u16,
        ellipsis: bool,
    ) -> FormatKey {
        FormatKey {
            family: style.family.clone(),
            weight: style.weight.numeric(),
            size_tenths: (style.size.max(4.0) * 10.0).round() as u32,
            align,
            valign,
            single_line: max_lines <= 1,
            ellipsis,
        }
    }

    fn get_or_create_format(&self, key: &FormatKey, style_size: f32) -> Option<IDWriteTextFormat> {
        let mut cache = self.formats.borrow_mut();
        if let Some((fmt, _)) = cache.get(key) {
            return Some(fmt.clone());
        }
        if cache.len() >= MAX_CACHED_FORMATS {
            cache.clear();
        }

        let family_h = HSTRING::from(key.family.as_str());
        let fmt = unsafe {
            self.factory.CreateTextFormat(
                &family_h,
                self.font_collection.as_ref(),
                DWRITE_FONT_WEIGHT(i32::from(key.weight)),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                style_size.max(4.0),
                &self.locale,
            )
        }
        .ok()?;

        if let Some(ref fallback) = self.system_fallback {
            if let Ok(fmt1) = fmt.cast::<IDWriteTextFormat1>() {
                unsafe {
                    let _ = fmt1.SetFontFallback(fallback);
                }
            }
        }

        unsafe {
            let dwrite_align = match key.align {
                TextAlign::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
            };
            let _ = fmt.SetTextAlignment(dwrite_align);

            let dwrite_valign = match key.valign {
                VerticalAlign::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                VerticalAlign::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                VerticalAlign::Bottom => DWRITE_PARAGRAPH_ALIGNMENT_FAR,
            };
            let _ = fmt.SetParagraphAlignment(dwrite_valign);

            let wrapping = if key.single_line {
                DWRITE_WORD_WRAPPING_NO_WRAP
            } else {
                DWRITE_WORD_WRAPPING_EMERGENCY_BREAK
            };
            let _ = fmt.SetWordWrapping(wrapping);
        }

        let ellipsis_sign = if key.ellipsis {
            unsafe { self.factory.CreateEllipsisTrimmingSign(&fmt) }.ok()
        } else {
            None
        };
        if let Some(ref sign) = ellipsis_sign {
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            unsafe {
                let _ = fmt.SetTrimming(&trimming, sign);
            }
        }

        cache.insert(key.clone(), (fmt.clone(), ellipsis_sign));
        Some(fmt)
    }

    /// Drops cached `IDWriteTextLayout` COM objects when trimming idle/minimized memory.
    pub fn clear_layout_cache(&self) {
        self.layouts.borrow_mut().clear();
    }

    /// Returns a cached or freshly shaped DirectWrite text layout with active system CJK/emoji
    /// fallback (`<= 96` LRU entries).
    #[allow(clippy::too_many_arguments)]
    pub fn create_layout(
        &self,
        text: &str,
        style: &TextStyle,
        max_width: f32,
        max_height: f32,
        align: TextAlign,
        valign: VerticalAlign,
        max_lines: u16,
        ellipsis: bool,
    ) -> Option<IDWriteTextLayout> {
        let mw = max_width.max(1.0);
        let mh = max_height.max(1.0);
        let fmt_key = Self::make_format_key(style, align, valign, max_lines, ellipsis);

        // Cache recurring UI text layouts up to 240 bytes (eliminates UTF-16 & COM allocs per frame).
        let cacheable = text.len() <= 240;
        let layout_key = cacheable.then(|| LayoutKey {
            format: fmt_key.clone(),
            width_q: (mw * 2.0).round() as u32,
            height_q: (mh * 2.0).round() as u32,
            text: text.to_owned(),
        });
        if let Some(ref lk) = layout_key {
            if let Some(hit) = self.layouts.borrow_mut().get(lk) {
                return Some(hit);
            }
        }

        let fmt = self.get_or_create_format(&fmt_key, style.size)?;
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe { self.factory.CreateTextLayout(&utf16, &fmt, mw, mh) }.ok()?;

        if let Some(ref fallback) = self.system_fallback {
            if let Ok(layout2) = layout.cast::<IDWriteTextLayout2>() {
                unsafe {
                    let _ = layout2.SetFontFallback(fallback);
                }
            }
        }

        if let Some(lk) = layout_key {
            self.layouts.borrow_mut().insert(lk, layout.clone());
        }
        Some(layout)
    }
}

impl TextMeasurer for DWriteEngine {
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
        let mw = max_width
            .filter(|w| w.is_finite() && *w > 0.0)
            .unwrap_or(10_000.0);
        let mh = if max_lines <= 1 {
            style.line_height.max(style.size * 1.3)
        } else {
            f32::from(max_lines) * style.line_height.max(style.size * 1.3)
        };
        let Some(layout) = self.create_layout(
            text,
            style,
            mw,
            mh,
            TextAlign::Start,
            VerticalAlign::Top,
            max_lines,
            false,
        ) else {
            return Size::new(
                text.chars().count() as f32 * style.size * 0.58,
                style.size * 1.25,
            );
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if unsafe { layout.GetMetrics(&mut metrics) }.is_ok() {
            Size::new(
                metrics.widthIncludingTrailingWhitespace.ceil(),
                metrics.height.ceil(),
            )
        } else {
            Size::new(
                text.chars().count() as f32 * style.size * 0.58,
                style.size * 1.25,
            )
        }
    }
}

impl Drop for DWriteEngine {
    fn drop(&mut self) {
        // Release all cached layouts, formats, and the custom font collection BEFORE unregistering
        // the in-memory font file loader from the DirectWrite factory.
        self.layouts.borrow_mut().clear();
        self.formats.borrow_mut().clear();
        self.font_collection = None;
        if let Some(loader) = self.in_memory_loader.take() {
            if let Ok(base) = loader.cast::<IDWriteFontFileLoader>() {
                unsafe {
                    let _ = self.factory.UnregisterFontFileLoader(&base);
                }
            }
        }
    }
}

/// Builds an `IDWriteFontCollection` combining embedded static TTF fonts (`Google Sans`) with the
/// complete Windows system font set so DirectWrite resolves both custom and CJK/emoji fonts.
fn build_merged_font_collection(
    factory: &IDWriteFactory5,
    embedded_fonts: &[FontFaceData],
) -> (
    Option<IDWriteFontCollection>,
    Option<IDWriteInMemoryFontFileLoader>,
) {
    if embedded_fonts.is_empty() {
        return (None, None);
    }
    let Ok(loader) = (unsafe { factory.CreateInMemoryFontFileLoader() }) else {
        return (None, None);
    };
    let loader_base: IDWriteFontFileLoader = match loader.cast() {
        Ok(b) => b,
        Err(_) => return (None, None),
    };
    if unsafe { factory.RegisterFontFileLoader(&loader_base) }.is_err() {
        return (None, None);
    }

    let Ok(builder) = (unsafe { factory.CreateFontSetBuilder() }) else {
        return (None, Some(loader));
    };

    let owner: IUnknown = StaticFontDataOwner.into();
    let mut added_any = false;
    for face in embedded_fonts {
        if face.bytes.is_empty() {
            continue;
        }
        // SAFETY: `face.bytes` has `'static` lifetime and `owner` is a non-null `IUnknown`, so
        // DirectWrite references the static PE `.rdata` bytes directly with zero heap duplication.
        let file_res = unsafe {
            loader.CreateInMemoryFontFileReference(
                factory,
                face.bytes.as_ptr() as *const c_void,
                face.bytes.len() as u32,
                &owner,
            )
        };
        if let Ok(font_file) = file_res {
            if unsafe { builder.AddFontFile(&font_file) }.is_ok() {
                added_any = true;
            }
        }
    }

    if !added_any {
        return (None, Some(loader));
    }

    if let Ok(system_set) = unsafe { factory.GetSystemFontSet() } {
        unsafe {
            let _ = builder.AddFontSet(&system_set);
        }
    }

    let Ok(font_set) = (unsafe { builder.CreateFontSet() }) else {
        return (None, Some(loader));
    };
    let Ok(collection1): Result<IDWriteFontCollection1, _> =
        (unsafe { factory.CreateFontCollectionFromFontSet(&font_set) })
    else {
        return (None, Some(loader));
    };
    let collection: Option<IDWriteFontCollection> = collection1.cast().ok();
    (collection, Some(loader))
}

/// Converts a Rust `&str` into a null-terminated UTF-16 buffer for Win32 APIs.
pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Convenience helper returning a `PCWSTR` pointing into a null-terminated UTF-16 slice.
#[inline]
pub fn as_pcwstr(wide: &[u16]) -> PCWSTR {
    PCWSTR(wide.as_ptr())
}
