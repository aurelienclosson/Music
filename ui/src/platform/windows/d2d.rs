//! Direct3D 11 + DXGI 1.2 DirectComposition (`CreateSwapChainForComposition` + `IDCompositionDevice`)
//! + Direct2D 1.1 hardware-accelerated compositor and GPU bitmap cache.
//!
//! Renders `mizu` [`DisplayList`]s through native Windows DirectComposition with:
//! - Zero NVIDIA App game detection (`CreateSwapChainForComposition` instead of `ForHwnd`),
//! - Zero GDI/DWM redirection bitmap (`WS_EX_NOREDIRECTIONBITMAP` -> -4..8 MiB RAM),
//! - Flicker-free live resize via `IDCompositionDevice::Commit()`,
//! - `Present1` dirty-rect presentation (`DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL`) when only a bounded
//!   sub-region (such as the `PixelWave` player bar) animates,
//! - Crisp `D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE` text rendering on dark Espresso backgrounds, and
//! - Transparent recovery from `DXGI_ERROR_DEVICE_REMOVED`.

use std::collections::HashMap;
use std::ffi::c_void;

use windows::core::Interface;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1SolidColorBrush, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIDevice3, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, IDXGISwapChain2,
    DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_MWA_NO_ALT_ENTER, DXGI_PRESENT,
    DXGI_PRESENT_PARAMETERS, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

use crate::color::Color;
use crate::geometry::Rect;
use crate::platform::windows::d2d_brushes::to_d2d_color;
use crate::platform::windows::d2d_draw::{execute_display_list, DrawCache};
use crate::platform::windows::dwrite::DWriteEngine;
use crate::platform::BackendError;
use crate::scene::{DisplayList, ImageData, ImageId, PixelFormat};

struct DeviceBundle {
    _d3d_device: ID3D11Device,
    d2d_device: ID2D1Device,
    dc: ID2D1DeviceContext,
    swap_chain: IDXGISwapChain1,
    swap_flags: u32,
    frame_waitable: Option<HANDLE>,
    dcomp_device: Option<IDCompositionDevice>,
    _dcomp_target: Option<IDCompositionTarget>,
    _dcomp_visual: Option<IDCompositionVisual>,
    solid_brush: ID2D1SolidColorBrush,
    premultiplied_target: bool,
}

impl Drop for DeviceBundle {
    fn drop(&mut self) {
        if let Some(h) = self.frame_waitable.take() {
            if !h.is_invalid() {
                unsafe {
                    let _ = CloseHandle(h);
                }
            }
        }
    }
}

/// DirectComposition + Direct2D 1.1 hardware renderer bound to one Win32 `HWND`.
pub struct D2DRenderer {
    hwnd: HWND,
    d2d_factory: ID2D1Factory1,
    bundle: DeviceBundle,
    target_bitmap: Option<ID2D1Bitmap1>,
    bitmaps: HashMap<ImageId, ID2D1Bitmap1>,
    draw_cache: DrawCache,
    dpi: f32,
    phys_width: u32,
    phys_height: u32,
    full_frames_presented: u32,
}

impl D2DRenderer {
    /// Creates a Direct3D 11 + DirectComposition + Direct2D 1.1 device context bound to `hwnd`.
    pub fn new(hwnd: HWND, phys_width: u32, phys_height: u32, dpi: f32) -> Result<Self, BackendError> {
        let d2d_factory: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }
                .map_err(|e| BackendError::new(format!("D2D1CreateFactory failed: {e}")))?;

        let bundle =
            create_device_resources(&d2d_factory, hwnd, phys_width.max(1), phys_height.max(1))?;

        let mut renderer = Self {
            hwnd,
            d2d_factory,
            bundle,
            target_bitmap: None,
            bitmaps: HashMap::new(),
            draw_cache: DrawCache::new(),
            dpi: dpi.max(96.0),
            phys_width: phys_width.max(1),
            phys_height: phys_height.max(1),
            full_frames_presented: 0,
        };
        renderer.bind_backbuffer()?;
        Ok(renderer)
    }

    /// Updates swapchain physical pixel dimensions and Direct2D DPI cleanly on resize or DPI change.
    ///
    /// Returns `Ok(true)` if device recovery ran (clearing GPU bitmaps so the caller must reload).
    pub fn resize(
        &mut self,
        phys_width: u32,
        phys_height: u32,
        dpi: f32,
    ) -> Result<bool, BackendError> {
        let w = phys_width.max(1);
        let h = phys_height.max(1);
        let safe_dpi = dpi.max(96.0);
        if w == self.phys_width && h == self.phys_height && (safe_dpi - self.dpi).abs() < 0.1 {
            return Ok(false);
        }
        self.dpi = safe_dpi;
        self.phys_width = w;
        self.phys_height = h;
        self.full_frames_presented = 0;

        unsafe {
            self.bundle.dc.SetTarget(None);
        }
        self.target_bitmap = None;

        let res = unsafe {
            self.bundle.swap_chain.ResizeBuffers(
                0,
                w,
                h,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                windows::Win32::Graphics::Dxgi::DXGI_SWAP_CHAIN_FLAG(self.bundle.swap_flags as i32),
            )
        };
        if let Err(err) = res {
            if err.code() == DXGI_ERROR_DEVICE_REMOVED || err.code() == DXGI_ERROR_DEVICE_RESET {
                self.recreate_device()?;
                return Ok(true);
            }
            return Err(BackendError::new(format!("ResizeBuffers failed: {err}")));
        }
        self.bind_backbuffer()?;
        Ok(false)
    }

    /// Invalidates the partial-present history so the next frame presents a complete surface
    /// (called when restoring from minimized or switching window mode).
    pub fn invalidate_full_frame(&mut self) {
        self.full_frames_presented = 0;
    }

    /// Uploads a decoded [`ImageData`] directly into GPU VRAM (`ID2D1Bitmap1`).
    pub fn upload_image(&mut self, id: ImageId, data: &ImageData) {
        if data.width == 0 || data.height == 0 {
            return;
        }
        let Some(expected_len) = (data.width as usize)
            .checked_mul(data.height as usize)
            .and_then(|n| n.checked_mul(4))
        else {
            return;
        };
        let bgra_owned;
        let pixels: &[u8] = match data.format {
            PixelFormat::Bgra8Premul => {
                if data.pixels.len() < expected_len {
                    return;
                }
                &data.pixels
            }
            PixelFormat::Rgba8 => {
                let Some(converted) =
                    ImageData::from_rgba8_as_bgra_premul(data.width, data.height, &data.pixels)
                else {
                    return;
                };
                bgra_owned = converted;
                &bgra_owned.pixels
            }
        };
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let size = D2D_SIZE_U {
            width: data.width,
            height: data.height,
        };
        let pitch = data.width.saturating_mul(4);
        if let Ok(bmp) = unsafe {
            self.bundle
                .dc
                .CreateBitmap(size, Some(pixels.as_ptr() as *const c_void), pitch, &props)
        } {
            self.bitmaps.insert(id, bmp);
        }
    }

    /// Releases a GPU bitmap immediately on LRU eviction.
    pub fn evict_image(&mut self, id: ImageId) {
        self.bitmaps.remove(&id);
    }

    /// Purges unused pooled Direct2D intermediate layers (`PushLayer` buffers from Sanctuary)
    /// and trims DXGI/D3D11 staging caches to reclaim peak RAM immediately.
    pub fn trim_gpu_memory(&self) {
        unsafe {
            self.bundle.d2d_device.ClearResources(0);
        }
        if let Ok(dxgi3) = self.bundle._d3d_device.cast::<IDXGIDevice3>() {
            unsafe {
                dxgi3.Trim();
            }
        }
    }

    /// Returns the native DXGI VSync waitable handle (`GetFrameLatencyWaitableObject`) for exact
    /// 60 / 120 / 144 / 240 Hz ProMotion-style frame pacing without polling.
    #[inline]
    pub fn frame_waitable_handle(&self) -> Option<HANDLE> {
        self.bundle.frame_waitable
    }

    /// Returns `true` only once all 3 triple-buffered backbuffers have been presented cleanly.
    #[inline]
    pub fn can_partial_present(&self) -> bool {
        self.full_frames_presented >= 3 && self.target_bitmap.is_some()
    }

    /// Renders `scene` and presents it via DXGI `Present1` (with dirty-rect optimization when safe).
    ///
    /// Returns `Ok(true)` if device recovery occurred (caller should reload disk-cached covers).
    pub fn render(&mut self, scene: &DisplayList, dwrite: &DWriteEngine) -> Result<bool, BackendError> {
        if self.target_bitmap.is_none() {
            self.bind_backbuffer()?;
        }

        let aligned_dirty = scene
            .dirty_rect
            .filter(|r| !r.is_empty() && self.full_frames_presented >= 3)
            .and_then(|r| self.dip_to_aligned_dirty_pair(r));
        let mut phys_rects: Vec<RECT> = Vec::new();
        let mut dip_rects: Vec<Rect> = Vec::new();
        if let Some((phys, dip)) = aligned_dirty {
            phys_rects.push(phys);
            dip_rects.push(dip);
            for &extra in &scene.extra_dirty_rects {
                if let Some((ep, ed)) = self.dip_to_aligned_dirty_pair(extra) {
                    phys_rects.push(ep);
                    dip_rects.push(ed);
                }
            }
        }

        unsafe {
            self.bundle.dc.BeginDraw();
        }
        execute_display_list(
            &self.bundle.dc,
            &self.d2d_factory,
            &self.bundle.solid_brush,
            dwrite,
            &self.bitmaps,
            &mut self.draw_cache,
            scene,
            &dip_rects,
        );
        let end_res = unsafe { self.bundle.dc.EndDraw(None, None) };

        let present_hr = if !phys_rects.is_empty() {
            let params = DXGI_PRESENT_PARAMETERS {
                DirtyRectsCount: phys_rects.len() as u32,
                pDirtyRects: phys_rects.as_mut_ptr(),
                pScrollRect: std::ptr::null_mut(),
                pScrollOffset: std::ptr::null_mut(),
            };
            unsafe {
                self.bundle
                    .swap_chain
                    .Present1(1, DXGI_PRESENT(0), &params)
            }
        } else {
            let params = DXGI_PRESENT_PARAMETERS::default();
            let hr = unsafe {
                self.bundle
                    .swap_chain
                    .Present1(1, DXGI_PRESENT(0), &params)
            };
            if hr.is_ok() {
                self.full_frames_presented = self.full_frames_presented.saturating_add(1);
            }
            hr
        };

        if let Some(ref dcomp) = self.bundle.dcomp_device {
            if self.full_frames_presented <= 3 {
                unsafe {
                    let _ = dcomp.Commit();
                }
            }
        }

        if end_res.is_err()
            || present_hr == DXGI_ERROR_DEVICE_REMOVED
            || present_hr == DXGI_ERROR_DEVICE_RESET
        {
            self.recreate_device()?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Computes pixel-exact aligned `(phys_rect, dip_rect)` covering identical physical pixels so
    /// Direct2D clears/draws 100% of `DXGI_PRESENT_PARAMETERS::pDirtyRects` with zero 1px halo.
    fn dip_to_aligned_dirty_pair(&self, dip: Rect) -> Option<(RECT, Rect)> {
        let scale = (self.dpi / 96.0).max(1.0);
        let max_w = self.phys_width as i32;
        let max_h = self.phys_height as i32;
        let left = (dip.x * scale).floor().clamp(0.0, max_w as f32) as i32;
        let top = (dip.y * scale).floor().clamp(0.0, max_h as f32) as i32;
        let right = (dip.right() * scale).ceil().clamp(0.0, max_w as f32) as i32;
        let bottom = (dip.bottom() * scale).ceil().clamp(0.0, max_h as f32) as i32;
        if right <= left || bottom <= top {
            None
        } else {
            let phys = RECT { left, top, right, bottom };
            let aligned_dip = Rect::new(
                left as f32 / scale,
                top as f32 / scale,
                (right - left) as f32 / scale,
                (bottom - top) as f32 / scale,
            );
            Some((phys, aligned_dip))
        }
    }

    fn bind_backbuffer(&mut self) -> Result<(), BackendError> {
        let surface: IDXGISurface = unsafe { self.bundle.swap_chain.GetBuffer(0) }
            .map_err(|e| BackendError::new(format!("GetBuffer(0) failed: {e}")))?;

        let alpha_mode = if self.bundle.premultiplied_target {
            D2D1_ALPHA_MODE_PREMULTIPLIED
        } else {
            D2D1_ALPHA_MODE_IGNORE
        };
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: alpha_mode,
            },
            dpiX: self.dpi,
            dpiY: self.dpi,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let target = unsafe { self.bundle.dc.CreateBitmapFromDxgiSurface(&surface, Some(&props)) }
            .map_err(|e| BackendError::new(format!("CreateBitmapFromDxgiSurface failed: {e}")))?;

        unsafe {
            self.bundle.dc.SetTarget(&target);
            self.bundle.dc.SetDpi(self.dpi, self.dpi);
            self.bundle
                .dc
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        self.target_bitmap = Some(target);
        Ok(())
    }

    fn recreate_device(&mut self) -> Result<(), BackendError> {
        unsafe {
            self.bundle.dc.SetTarget(None);
        }
        self.target_bitmap = None;
        self.bitmaps.clear();
        self.draw_cache.clear_com_caches();
        self.full_frames_presented = 0;

        self.bundle = create_device_resources(
            &self.d2d_factory,
            self.hwnd,
            self.phys_width.max(1),
            self.phys_height.max(1),
        )?;
        self.bind_backbuffer()
    }
}

fn create_device_resources(
    d2d_factory: &ID2D1Factory1,
    hwnd: HWND,
    width: u32,
    height: u32,
) -> Result<DeviceBundle, BackendError> {
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];

    let mut device_opt = None;
    let hw_res = unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device_opt),
            None,
            None,
        )
    };
    if hw_res.is_err() || device_opt.is_none() {
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device_opt),
                None,
                None,
            )
        }
        .map_err(|e| BackendError::new(format!("D3D11CreateDevice (WARP) failed: {e}")))?;
    }
    let d3d_device =
        device_opt.ok_or_else(|| BackendError::new("D3D11CreateDevice returned null device"))?;

    let dxgi_device: IDXGIDevice = d3d_device
        .cast()
        .map_err(|e| BackendError::new(format!("IDXGIDevice cast failed: {e}")))?;
    let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_device) }
        .map_err(|e| BackendError::new(format!("ID2D1Factory1::CreateDevice failed: {e}")))?;
    let dc = unsafe { d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }
        .map_err(|e| BackendError::new(format!("CreateDeviceContext failed: {e}")))?;

    let adapter = unsafe { dxgi_device.GetAdapter() }
        .map_err(|e| BackendError::new(format!("GetAdapter failed: {e}")))?;
    let dxgi_factory: IDXGIFactory2 = unsafe { adapter.GetParent() }
        .map_err(|e| BackendError::new(format!("IDXGIFactory2 GetParent failed: {e}")))?;

    // Primary path: DirectComposition (`CreateSwapChainForComposition` + `IDCompositionDevice`).
    // Avoids NVIDIA App 3D game heuristics, removes GDI redirection bitmaps, and gives flicker-free
    // atomic resize with `DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL` + `Present1` dirty rects.
    let waitable_flag = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32;
    let mut comp_desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width.max(1),
        Height: height.max(1),
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        Stereo: false.into(),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 3,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        Flags: waitable_flag,
    };

    let dcomp_attempt = (|| -> Result<
        (
            IDXGISwapChain1,
            u32,
            IDCompositionDevice,
            IDCompositionTarget,
            IDCompositionVisual,
            bool,
        ),
        windows::core::Error,
    > {
        let dcomp_device: IDCompositionDevice = unsafe { DCompositionCreateDevice(&dxgi_device) }?;
        let dcomp_target = unsafe { dcomp_device.CreateTargetForHwnd(hwnd, true) }?;
        let dcomp_visual = unsafe { dcomp_device.CreateVisual() }?;
        let (swap_chain, flags_used, premul) = match unsafe {
            dxgi_factory.CreateSwapChainForComposition(&d3d_device, &comp_desc, None)
        } {
            Ok(sc) => (sc, waitable_flag, true),
            Err(_) => {
                comp_desc.Flags = 0;
                match unsafe {
                    dxgi_factory.CreateSwapChainForComposition(&d3d_device, &comp_desc, None)
                } {
                    Ok(sc) => (sc, 0, true),
                    Err(_) => {
                        comp_desc.AlphaMode = DXGI_ALPHA_MODE_IGNORE;
                        let sc = unsafe {
                            dxgi_factory.CreateSwapChainForComposition(&d3d_device, &comp_desc, None)
                        }?;
                        (sc, 0, false)
                    }
                }
            }
        };
        unsafe {
            dcomp_visual.SetContent(&swap_chain)?;
            dcomp_target.SetRoot(&dcomp_visual)?;
            dcomp_device.Commit()?;
        }
        Ok((
            swap_chain,
            flags_used,
            dcomp_device,
            dcomp_target,
            dcomp_visual,
            premul,
        ))
    })();

    let (swap_chain, swap_flags, dcomp_device, dcomp_target, dcomp_visual, premultiplied_target) =
        match dcomp_attempt {
            Ok((sc, fl, dev, tgt, vis, premul)) => {
                (sc, fl, Some(dev), Some(tgt), Some(vis), premul)
            }
            Err(_) => {
                // Rare legacy fallback if DirectComposition is unavailable (e.g. headless RDP/Wine).
                comp_desc.AlphaMode = DXGI_ALPHA_MODE_IGNORE;
                comp_desc.Flags = 0;
                let sc = unsafe {
                    dxgi_factory.CreateSwapChainForHwnd(&d3d_device, hwnd, &comp_desc, None, None)
                }
                .map_err(|e| BackendError::new(format!("CreateSwapChainForHwnd failed: {e}")))?;
                (sc, 0, None, None, None, false)
            }
        };

    let frame_waitable = if (swap_flags & waitable_flag) != 0 {
        swap_chain.cast::<IDXGISwapChain2>().ok().and_then(|sc2| unsafe {
            // Latency 2 with triple-buffered FLIP_SEQUENTIAL unlocks full 120/144/240 Hz VSync
            // without dropping every other VBlank under Windows 11 DirectComposition.
            let _ = sc2.SetMaximumFrameLatency(2);
            let h = sc2.GetFrameLatencyWaitableObject();
            (!h.is_invalid()).then_some(h)
        })
    } else {
        None
    };

    unsafe {
        let _ = dxgi_factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER);
    }

    let solid_brush = unsafe { dc.CreateSolidColorBrush(&to_d2d_color(Color::WHITE), None) }
        .map_err(|e| BackendError::new(format!("CreateSolidColorBrush failed: {e}")))?;

    Ok(DeviceBundle {
        _d3d_device: d3d_device,
        d2d_device,
        dc,
        swap_chain,
        swap_flags,
        frame_waitable,
        dcomp_device,
        _dcomp_target: dcomp_target,
        _dcomp_visual: dcomp_visual,
        solid_brush,
        premultiplied_target,
    })
}
