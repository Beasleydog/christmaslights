//! GPU plumbing: D3D11 -> Direct2D device context, and one DirectComposition
//! swap chain per overlay window. Composition swap chains give true per-pixel
//! alpha with zero GDI involvement, which keeps the overlay nearly free.

use crate::sprites::{Img, SpriteSet};
use windows::core::{Interface, Result};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

pub struct Gpu {
    pub d3d: ID3D11Device,
    pub factory: ID2D1Factory1,
    pub dc: ID2D1DeviceContext,
    pub dxgi_factory: IDXGIFactory2,
    pub dcomp: IDCompositionDevice,
    pub brush: ID2D1SolidColorBrush,
    pub triangle: std::cell::OnceCell<ID2D1PathGeometry>,
    pub round: ID2D1StrokeStyle,
    /// Sprite batches (Windows 10 1703+): many bitmaps in one draw call. None on older systems.
    pub dc3: Option<ID2D1DeviceContext3>,
    batch: Option<ID2D1SpriteBatch>,
}

impl Gpu {
    pub fn new() -> Result<Gpu> {
        unsafe {
            let mut d3d: Option<ID3D11Device> = None;
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
            let hw = if force_cpu() { Err(windows::core::Error::empty()) } else { D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                flags,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                None,
            ) };
            if hw.is_err() {
                d3d = None;
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    HMODULE::default(),
                    flags,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    None,
                )?;
            }
            let d3d = d3d.unwrap();
            let dxgi_device: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let device = factory.CreateDevice(&dxgi_device)?;
            let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let dxgi_factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)?;
            let brush = dc.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES1 {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 10.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                    transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
                },
                None,
            )?
            .cast()?;
            let dc3: Option<ID2D1DeviceContext3> = if std::env::var_os("HL_NO_BATCH").is_some() { None } else { dc.cast().ok() };
            let batch = dc3.as_ref().and_then(|d| d.CreateSpriteBatch().ok());
            let dc3 = if batch.is_some() { dc3 } else { None };
            Ok(Gpu { triangle: Default::default(), d3d, factory, dc, dxgi_factory, dcomp, brush, round, dc3, batch })
        }
    }

    pub fn upload(&self, img: &Img) -> Result<GpuImg> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bmp = self.dc.CreateBitmap(
                D2D_SIZE_U { width: img.w, height: img.h },
                Some(img.px.as_ptr() as *const _),
                img.w * 4,
                &props,
            )?;
            Ok(GpuImg {
                bmp: bmp.cast()?,
                rect: D2D_RECT_F {
                    left: img.ox,
                    top: img.oy,
                    right: img.ox + img.w as f32,
                    bottom: img.oy + img.h as f32,
                },
            })
        }
    }

    pub fn upload_set(&self, s: &SpriteSet) -> Result<GpuSprites> {
        Ok(GpuSprites {
            glow: self.upload(&s.glow)?,
            body: self.upload(&s.body)?,
            core: self.upload(&s.core)?,
            top: self.upload(&s.top)?,
            star: self.upload(&s.star)?,
        })
    }

    pub fn create_surface(&self, hwnd: HWND, w: u32, h: u32) -> Result<Surface> {
        unsafe {
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w.max(1),
                Height: h.max(1),
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: 0,
            };
            let swap = self.dxgi_factory.CreateSwapChainForComposition(&self.d3d, &desc, None)?;
            let target = self.dcomp.CreateTargetForHwnd(hwnd, true)?;
            let visual = self.dcomp.CreateVisual()?;
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            self.dcomp.Commit()?;
            let surface: IDXGISurface = swap.GetBuffer(0)?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            let bitmap = self.dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
            Ok(Surface { swap, _target: target, _visual: visual, bitmap })
        }
    }

    /// An offscreen premultiplied bitmap that can be drawn into and then drawn from.
    pub fn target_bitmap(&self, w: u32, h: u32) -> Result<ID2D1Bitmap1> {
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                colorContext: std::mem::ManuallyDrop::new(None),
            };
            self.dc.CreateBitmap(
                D2D_SIZE_U { width: w.max(1), height: h.max(1) },
                None,
                0,
                &props,
            )
        }
    }

    /// Opacity mask for the cursor hole: clear in the middle, opaque outside.
    pub fn hole_brush(&self, cx: f32, cy: f32, r: f32) -> Option<ID2D1Brush> {
        unsafe {
            let rt: ID2D1RenderTarget = self.dc.cast().ok()?;
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: color(1.0, 1.0, 1.0, 0.0) },
                D2D1_GRADIENT_STOP { position: 0.55, color: color(1.0, 1.0, 1.0, 0.0) },
                D2D1_GRADIENT_STOP { position: 1.0, color: color(1.0, 1.0, 1.0, 1.0) },
            ];
            let coll = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: D2D_POINT_2F { x: cx, y: cy },
                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                radiusX: r,
                radiusY: r,
            };
            let b = rt.CreateRadialGradientBrush(&props, None, &coll).ok()?;
            b.cast().ok()
        }
    }

    pub fn polyline(&self, pts: &[(f32, f32)]) -> Result<ID2D1PathGeometry> {
        unsafe {
            let geo = self.factory.CreatePathGeometry()?;
            let sink = geo.Open()?;
            if let Some(&(x, y)) = pts.first() {
                sink.BeginFigure(D2D_POINT_2F { x, y }, D2D1_FIGURE_BEGIN_HOLLOW);
                let rest: Vec<D2D_POINT_2F> = pts[1..].iter().map(|&(x, y)| D2D_POINT_2F { x, y }).collect();
                sink.AddLines(&rest);
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
            }
            sink.Close()?;
            Ok(geo.cast()?)
        }
    }
}

pub struct GpuImg {
    pub bmp: ID2D1Bitmap,
    pub rect: D2D_RECT_F,
}

pub struct GpuSprites {
    pub glow: GpuImg,
    pub body: GpuImg,
    pub core: GpuImg,
    /// shading + socket, pre-composited
    pub top: GpuImg,
    /// sparkle glint
    pub star: GpuImg,
}

pub struct Surface {
    pub swap: IDXGISwapChain1,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    pub bitmap: ID2D1Bitmap1,
}

/// `HOLIDAYLIGHTS_CPU=1` forces software rendering (WARP) for testing.
pub fn force_cpu() -> bool {
    std::env::var_os("HOLIDAYLIGHTS_CPU").is_some_and(|v| v != "0")
}

pub fn color(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

pub fn identity() -> Matrix3x2 {
    Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 }
}

impl Gpu {
    /// Closed, filled polygon.
    pub fn polygon(&self, pts: &[(f32, f32)]) -> Result<ID2D1PathGeometry> {
        unsafe {
            let geo = self.factory.CreatePathGeometry()?;
            let sink = geo.Open()?;
            if let Some(&(x, y)) = pts.first() {
                sink.BeginFigure(D2D_POINT_2F { x, y }, D2D1_FIGURE_BEGIN_FILLED);
                let rest: Vec<D2D_POINT_2F> = pts[1..].iter().map(|&(x, y)| D2D_POINT_2F { x, y }).collect();
                sink.AddLines(&rest);
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            }
            sink.Close()?;
            Ok(geo.cast()?)
        }
    }
}

/// Sprites queued for one sprite-batch draw: where each goes (in its own local frame),
/// a colour to multiply it by, and the transform that places it.
#[derive(Default)]
pub struct SpriteList {
    dst: Vec<D2D_RECT_F>,
    col: Vec<D2D1_COLOR_F>,
    xf: Vec<Matrix3x2>,
}

impl SpriteList {
    pub fn clear(&mut self) {
        self.dst.clear();
        self.col.clear();
        self.xf.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.dst.is_empty()
    }
    pub fn len(&self) -> usize {
        self.dst.len()
    }
    pub fn push(&mut self, dst: D2D_RECT_F, col: D2D1_COLOR_F, xf: Matrix3x2) {
        self.dst.push(dst);
        self.col.push(col);
        self.xf.push(xf);
    }
    pub fn iter(&self) -> impl Iterator<Item = (&D2D_RECT_F, &D2D1_COLOR_F, &Matrix3x2)> {
        self.dst.iter().zip(&self.col).zip(&self.xf).map(|((d, c), x)| (d, c, x))
    }
}

impl Gpu {
    pub fn can_batch(&self) -> bool {
        self.dc3.is_some()
    }

    /// Draw every sprite in `list` from `bmp` in one call. The caller must have begun drawing
    /// on `dc`; the current primitive blend applies. Leaves the transform at identity.
    pub fn draw_batch(&self, bmp: &ID2D1Bitmap, list: &SpriteList) -> Result<()> {
        let (Some(dc3), Some(batch)) = (self.dc3.as_ref(), self.batch.as_ref()) else {
            return Err(windows::core::Error::empty());
        };
        let n = list.len() as u32;
        if n == 0 {
            return Ok(());
        }
        unsafe {
            batch.Clear();
            batch.AddSprites(
                n,
                list.dst.as_ptr(),
                None,
                Some(list.col.as_ptr()),
                Some(list.xf.as_ptr()),
                std::mem::size_of::<D2D_RECT_F>() as u32,
                0,
                std::mem::size_of::<D2D1_COLOR_F>() as u32,
                std::mem::size_of::<Matrix3x2>() as u32,
            )?;
            // sprite batches need aliased mode; the bitmaps carry their own soft edges
            let aa = self.dc.GetAntialiasMode();
            self.dc.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            self.dc.SetTransform(&identity());
            dc3.DrawSpriteBatch(batch, 0, n, bmp, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_SPRITE_OPTIONS_NONE);
            self.dc.SetAntialiasMode(aa);
        }
        Ok(())
    }
}
