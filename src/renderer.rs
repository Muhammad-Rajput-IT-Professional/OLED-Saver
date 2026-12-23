use crate::ui_layout::Card;
use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::null_mut;
use windows::core::{Error, HRESULT};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, StretchBlt,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC, SRCCOPY,
};
use windows::Win32::Graphics::Gdi::{HBITMAP, HGDIOBJ};
use windows::Win32::Graphics::GdiPlus::{
    CompositingModeSourceCopy, FillModeAlternate, GdipAddPathArc, GdipAddPathRectangle,
    GdipClosePathFigure, GdipCreateBitmapFromScan0, GdipCreateFromHDC, GdipCreateLineBrushFromRect,
    GdipCreatePath, GdipCreatePen1, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics,
    GdipDeletePath, GdipDeletePen, GdipDisposeImage, GdipDrawImageRectRectI, GdipDrawPath,
    GdipFillPath, GdipGetImageGraphicsContext, GdipSetCompositingMode, GdipSetInterpolationMode,
    GdipSetPageUnit, GdipSetPixelOffsetMode, GdipSetSmoothingMode, GdiplusShutdown, GdiplusStartup,
    GdiplusStartupInput, GpBitmap, GpBrush, GpGraphics, GpImage, GpLineGradient, GpPath, GpPen,
    GpSolidFill, InterpolationModeNearestNeighbor, LinearGradientModeVertical, PixelOffsetModeHalf,
    RectF, SmoothingModeAntiAlias, UnitPixel, WrapModeClamp,
};

const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000e_200b;

pub struct GdiPlusSession(usize);

impl GdiPlusSession {
    pub fn start() -> windows::core::Result<Self> {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        let mut token = 0usize;
        let status = unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
        if status.0 == 0 {
            Ok(Self(token))
        } else {
            Err(status_error())
        }
    }
}

impl Drop for GdiPlusSession {
    fn drop(&mut self) {
        unsafe { GdiplusShutdown(self.0) }
    }
}

#[derive(PartialEq, Eq)]
struct BackdropKey {
    width: i32,
    height: i32,
    dark: bool,
    contrast: Option<(u32, u32)>,
    dpi: u32,
    scroll: i32,
    cards: Vec<Card>,
}

struct CachedBackdrop {
    key: BackdropKey,
    columns: BackdropColumns,
    dc: HDC,
    dib: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut std::ffi::c_void,
    bitmap: *mut GpBitmap,
}

#[derive(Clone, Copy)]
struct BackdropColumns {
    width: i32,
    edge: i32,
}

impl BackdropColumns {
    fn new(width: i32, dpi: u32) -> Self {
        // Cards have 24-DIP margins and 12-DIP corners; retain the stroke fringe too.
        let edge = ((38 * i64::from(dpi.max(96)) + 95) / 96).min(i64::from(i32::MAX / 2)) as i32;
        Self {
            width,
            edge: if width > edge.saturating_mul(2).saturating_add(1) {
                edge
            } else {
                0
            },
        }
    }

    fn storage_width(self) -> i32 {
        if self.edge == 0 {
            self.width
        } else {
            self.edge * 2 + 1
        }
    }
}

fn blit_cached(
    frame: &CachedBackdrop,
    destination: HDC,
    destination_x: i32,
    destination_y: i32,
    source_x: i32,
    source_y: i32,
    width: i32,
    height: i32,
) -> windows::core::Result<()> {
    unsafe {
        let edge = frame.columns.edge;
        if edge == 0 {
            return BitBlt(
                destination,
                destination_x,
                destination_y,
                width,
                height,
                frame.dc,
                source_x,
                source_y,
                SRCCOPY,
            );
        }
        let right = frame.key.width - edge;
        for (start, end, source, repeated) in [
            (0, edge, 0, false),
            (edge, right, edge, true),
            (right, frame.key.width, edge + 1, false),
        ] {
            let left = start.max(source_x);
            let length = end.min(source_x.saturating_add(width)) - left;
            if length <= 0 {
                continue;
            }
            let x = destination_x + left - source_x;
            if repeated {
                StretchBlt(
                    destination,
                    x,
                    destination_y,
                    length,
                    height,
                    frame.dc,
                    source,
                    source_y,
                    1,
                    height,
                    SRCCOPY,
                )
                .ok()?;
            } else {
                BitBlt(
                    destination,
                    x,
                    destination_y,
                    length,
                    height,
                    frame.dc,
                    source + left - start,
                    source_y,
                    SRCCOPY,
                )?;
            }
        }
        Ok(())
    }
}

impl Drop for CachedBackdrop {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.bitmap.cast());
        }
        release_dib(self.dc, self.dib, self.previous);
    }
}

fn draw_cached_backdrop(
    frame: &CachedBackdrop,
    destination: HDC,
    x: i32,
    y: i32,
) -> windows::core::Result<()> {
    unsafe {
        let mut graphics = null_mut();
        if GdipCreateFromHDC(destination, &mut graphics).0 != 0 {
            return Err(status_error());
        }
        let result = (|| {
            for status in [
                GdipSetPageUnit(graphics, UnitPixel),
                GdipSetPixelOffsetMode(graphics, PixelOffsetModeHalf),
                GdipSetInterpolationMode(graphics, InterpolationModeNearestNeighbor),
                GdipSetCompositingMode(graphics, CompositingModeSourceCopy),
            ] {
                if status.0 != 0 {
                    return Err(status_error());
                }
            }
            let edge = frame.columns.edge;
            let segments = if edge == 0 {
                [
                    (0, frame.key.width, 0, frame.key.width),
                    (0, 0, 0, 0),
                    (0, 0, 0, 0),
                ]
            } else {
                [
                    (0, edge, 0, edge),
                    (edge, frame.key.width - 2 * edge, edge, 1),
                    (frame.key.width - edge, edge, edge + 1, edge),
                ]
            };
            for (offset, width, source, source_width) in segments {
                if width <= 0 {
                    continue;
                }
                if GdipDrawImageRectRectI(
                    graphics,
                    frame.bitmap.cast(),
                    x + offset,
                    y,
                    width,
                    frame.key.height,
                    source,
                    0,
                    source_width,
                    frame.key.height,
                    UnitPixel,
                    std::ptr::null(),
                    0,
                    null_mut(),
                )
                .0 != 0
                {
                    return Err(status_error());
                }
            }
            Ok(())
        })();
        GdipDeleteGraphics(graphics);
        result
    }
}

thread_local! {
    static BACKDROP: RefCell<Option<CachedBackdrop>> = const { RefCell::new(None) };
    static CONTROL_SURFACE: RefCell<Option<CachedBackdrop>> = const { RefCell::new(None) };
}

pub fn clear_cache() {
    BACKDROP.with(|cache| *cache.borrow_mut() = None);
    CONTROL_SURFACE.with(|cache| *cache.borrow_mut() = None);
}

pub fn paint_buffered_control(destination: HDC, rect: RECT, mut paint: impl FnMut(HDC)) {
    use windows::Win32::Graphics::Gdi::{GdiFlush, RestoreDC, SaveDC};
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return;
    }
    CONTROL_SURFACE.with(|cache| {
        let Ok(mut cache) = cache.try_borrow_mut() else {
            paint(destination);
            return;
        };
        if cache
            .as_ref()
            .is_none_or(|frame| frame.key.width < width || frame.key.height < height)
        {
            let capacity_width = cache
                .as_ref()
                .map_or(width, |frame| frame.key.width.max(width));
            let capacity_height = cache
                .as_ref()
                .map_or(height, |frame| frame.key.height.max(height));
            *cache = None;
            *cache = create_backdrop(
                destination,
                BackdropKey {
                    width: capacity_width,
                    height: capacity_height,
                    dark: true,
                    contrast: Some((0xff000000, 0xffffffff)),
                    dpi: 96,
                    scroll: 0,
                    cards: Vec::new(),
                },
                BackdropColumns {
                    width: capacity_width,
                    edge: 0,
                },
            )
            .ok();
        }
        let Some(frame) = cache.as_ref() else {
            paint(destination);
            return;
        };
        unsafe {
            let saved = SaveDC(frame.dc);
            if saved == 0 {
                paint(destination);
                return;
            }
            paint(frame.dc);
            let _ = RestoreDC(frame.dc, saved);
            if !GdiFlush().as_bool() {
                paint(destination);
                return;
            }
            // These controls are opaque; native text drawing can clear their alpha bytes.
            let pixels = std::slice::from_raw_parts_mut(
                frame.bits.cast::<u32>(),
                (frame.key.width * frame.key.height) as usize,
            );
            for y in 0..height as usize {
                for pixel in &mut pixels[y * frame.key.width as usize..][..width as usize] {
                    *pixel |= 0xff000000;
                }
            }
            let result = BitBlt(
                destination,
                rect.left,
                rect.top,
                width,
                height,
                frame.dc,
                0,
                0,
                SRCCOPY,
            );
            if result.is_err() {
                paint(destination);
            }
        }
    });
}

pub fn blit_background_region(
    destination: HDC,
    source_x: i32,
    source_y: i32,
    width: i32,
    height: i32,
) -> bool {
    BACKDROP.with(|cache| {
        cache.borrow().as_ref().is_some_and(|frame| {
            paint_control_scanlines(frame, destination, source_x, source_y, width, height)
        })
    })
}

fn paint_control_scanlines(
    frame: &CachedBackdrop,
    destination: HDC,
    source_x: i32,
    source_y: i32,
    width: i32,
    height: i32,
) -> bool {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::{
        FillRect, GetStockObject, SetDCBrushColor, DC_BRUSH, HBRUSH,
    };
    if source_x < 0 || width <= 0 || source_x.saturating_add(width) > frame.key.width {
        return false;
    }
    let first = source_y.saturating_neg().max(0).min(height);
    let last = height.min(frame.key.height.saturating_sub(source_y));
    if first >= last {
        return false;
    }
    let column = |x: i32| {
        let edge = frame.columns.edge;
        if edge == 0 || x < edge {
            x
        } else if x < frame.key.width - edge {
            edge
        } else {
            x - frame.key.width + 2 * edge + 1
        }
    };
    let left = column(source_x) as usize;
    let right = column(source_x + width - 1) as usize;
    let stride = frame.columns.storage_width() as usize;
    let pixels = unsafe {
        std::slice::from_raw_parts(frame.bits.cast::<u32>(), stride * frame.key.height as usize)
    };
    let row_color = |y: i32| {
        let row = &pixels[(source_y + y) as usize * stride..][left..=right];
        let color = row[0];
        (color >> 24 == 255 && row.iter().all(|pixel| *pixel == color)).then_some(color)
    };
    // Parent-backed native DCs can leave edge pixels behind on cross-DC copies.
    // Composite the cached uniform scanline runs directly, without resampling.
    if (first..last).any(|y| row_color(y).is_none()) {
        return blit_cached(frame, destination, 0, 0, source_x, source_y, width, height).is_ok();
    }
    unsafe {
        let brush = HBRUSH(GetStockObject(DC_BRUSH).0);
        let mut start = first;
        let mut color = row_color(first).unwrap();
        let colorref = |color: u32| {
            COLORREF((color & 0xff00) | ((color >> 16) & 0xff) | ((color & 0xff) << 16))
        };
        let previous = SetDCBrushColor(destination, colorref(color));
        let mut success = true;
        for y in first + 1..=last {
            let next = if y < last { row_color(y) } else { None };
            if next != Some(color) {
                let rect = RECT {
                    left: 0,
                    top: start,
                    right: width,
                    bottom: y,
                };
                success &= FillRect(destination, &rect, brush) != 0;
                if let Some(next) = next {
                    color = next;
                    SetDCBrushColor(destination, colorref(color));
                    start = y;
                }
            }
        }
        SetDCBrushColor(destination, previous);
        success
    }
}

pub fn render_backdrop(
    destination: HDC,
    rect: RECT,
    dark: bool,
    high_contrast_colors: Option<(u32, u32)>,
    dpi: u32,
    scroll_offset: i32,
    cards: &[Card],
) -> windows::core::Result<()> {
    let width = rect.right.saturating_sub(rect.left).max(1);
    let height = rect.bottom.saturating_sub(rect.top).max(1);
    let key = BackdropKey {
        width,
        height,
        dark,
        contrast: high_contrast_colors,
        dpi,
        scroll: scroll_offset,
        cards: cards.to_vec(),
    };
    BACKDROP.with(|cache| -> windows::core::Result<()> {
        let mut cache = cache.borrow_mut();
        if let Some(frame) = cache.as_ref().filter(|frame| frame.key == key) {
            return draw_cached_backdrop(frame, destination, rect.left, rect.top);
        }
        // Drop the previous surface before allocating a resized one.
        *cache = None;
        let columns = BackdropColumns::new(width, dpi);
        let frame = create_backdrop(destination, key, columns)?;
        draw_cached_backdrop(&frame, destination, rect.left, rect.top)?;
        *cache = Some(frame);
        Ok(())
    })
}

fn create_backdrop(
    destination: HDC,
    key: BackdropKey,
    columns: BackdropColumns,
) -> windows::core::Result<CachedBackdrop> {
    let width = columns.storage_width();
    let height = key.height;
    let memory_dc = unsafe { CreateCompatibleDC(destination) };
    if memory_dc.is_invalid() {
        return Err(Error::from_win32());
    }

    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: width.saturating_mul(height).saturating_mul(4) as u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    let dib = match unsafe {
        CreateDIBSection(destination, &mut info, DIB_RGB_COLORS, &mut bits, None, 0)
    } {
        Ok(dib) => dib,
        Err(error) => {
            let _ = unsafe { DeleteDC(memory_dc) };
            return Err(error);
        }
    };
    if bits.is_null() {
        let _ = unsafe { DeleteObject(dib) };
        let _ = unsafe { DeleteDC(memory_dc) };
        return Err(Error::from_win32());
    }
    unsafe {
        std::ptr::write_bytes(bits, 0, width as usize * height as usize * 4);
    }
    let previous = unsafe { SelectObject(memory_dc, dib) };
    if previous.is_invalid() {
        unsafe {
            let _ = DeleteObject(dib);
            let _ = DeleteDC(memory_dc);
        }
        return Err(Error::from_win32());
    }

    let mut bitmap: *mut GpBitmap = null_mut();
    let status = unsafe {
        GdipCreateBitmapFromScan0(
            width,
            height,
            width.saturating_mul(4),
            PIXEL_FORMAT_32BPP_PARGB,
            Some(bits.cast()),
            &mut bitmap,
        )
    };
    if status.0 != 0 {
        release_dib(memory_dc, dib, previous);
        return Err(status_error());
    }

    let result = unsafe {
        render_gdip(
            bitmap,
            width,
            height,
            key.dark,
            key.contrast,
            key.dpi.max(96) as f32 / 96.0,
            key.scroll.max(0) as f32 * key.dpi.max(96) as f32 / 96.0,
            &key.cards,
        )
    };

    if let Err(error) = result {
        unsafe {
            GdipDisposeImage(bitmap.cast());
        }
        release_dib(memory_dc, dib, previous);
        return Err(error);
    }
    Ok(CachedBackdrop {
        key,
        columns,
        dc: memory_dc,
        dib,
        previous,
        bits,
        bitmap,
    })
}

pub fn draw_button_surface(
    destination: HDC,
    rect: RECT,
    dark: bool,
    high_contrast_colors: Option<(u32, u32)>,
    pressed: bool,
    disabled: bool,
    focused: bool,
    dpi: u32,
) -> windows::core::Result<()> {
    let width = rect.right.saturating_sub(rect.left);
    let height = rect.bottom.saturating_sub(rect.top);
    if width < 2 || height < 2 {
        return Ok(());
    }

    let mut graphics: *mut GpGraphics = null_mut();
    let status = unsafe { GdipCreateFromHDC(destination, &mut graphics) };
    if status.0 != 0 {
        return Err(status_error());
    }
    let scale = dpi.max(96) as f32 / 96.0;
    let status = unsafe { GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias) };
    if status.0 != 0 {
        unsafe { GdipDeleteGraphics(graphics) };
        return Err(status_error());
    }

    let (fill, default_border) = if let Some((background, foreground)) = high_contrast_colors {
        (background, foreground)
    } else if dark {
        match (pressed, disabled) {
            (_, true) => (argb(255, 25, 30, 40), argb(255, 54, 63, 78)),
            (true, false) => (argb(255, 47, 59, 77), argb(255, 74, 89, 112)),
            (false, false) => (argb(255, 36, 44, 58), argb(255, 55, 65, 82)),
        }
    } else {
        match (pressed, disabled) {
            (_, true) => (argb(255, 235, 238, 242), argb(255, 208, 214, 222)),
            (true, false) => (argb(255, 225, 231, 239), argb(255, 188, 198, 212)),
            (false, false) => (argb(255, 255, 255, 255), argb(255, 218, 223, 231)),
        }
    };
    let border = if focused && high_contrast_colors.is_none() {
        argb(255, 0, 120, 212)
    } else {
        default_border
    };

    let mut path: *mut GpPath = null_mut();
    let result = unsafe {
        fill_rounded_rect(
            graphics,
            &mut path,
            rect.left as f32 + 0.75 * scale,
            rect.top as f32 + 0.75 * scale,
            width as f32 - 1.5 * scale,
            height as f32 - 1.5 * scale,
            8.0 * scale,
            fill,
            border,
            false,
            scale,
            high_contrast_colors.is_none(),
        )
    };
    unsafe {
        if !path.is_null() {
            GdipDeletePath(path);
        }
        GdipDeleteGraphics(graphics);
    }
    result
}

unsafe fn render_gdip(
    bitmap: *mut GpBitmap,
    width: i32,
    height: i32,
    dark: bool,
    high_contrast_colors: Option<(u32, u32)>,
    scale: f32,
    scroll_offset: f32,
    cards: &[Card],
) -> windows::core::Result<()> {
    let mut graphics: *mut GpGraphics = null_mut();
    let mut status = GdipGetImageGraphicsContext(bitmap as *mut GpImage, &mut graphics);
    if status.0 != 0 {
        return Err(status_error());
    }
    status = GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
    if status.0 != 0 {
        GdipDeleteGraphics(graphics);
        return Err(status_error());
    }

    let mut path: *mut GpPath = null_mut();
    let result = (|| {
        let background = argb(
            255,
            if dark { 25 } else { 245 },
            if dark { 25 } else { 246 },
            if dark { 28 } else { 248 },
        );
        fill_rounded_rect(
            graphics,
            &mut path,
            0.0,
            0.0,
            width as f32,
            height as f32,
            0.0,
            high_contrast_colors
                .map(|colors| colors.0)
                .unwrap_or(background),
            0,
            true,
            scale,
            false,
        )?;

        for card in cards {
            fill_rounded_card(
                graphics,
                &mut path,
                width as f32,
                card.y as f32 * scale - scroll_offset,
                card.height as f32 * scale,
                dark,
                high_contrast_colors,
                scale,
            )?;
        }
        Ok(())
    })();
    if !path.is_null() {
        GdipDeletePath(path);
    }
    GdipDeleteGraphics(graphics);
    result
}

unsafe fn fill_rounded_card(
    graphics: *mut GpGraphics,
    path: &mut *mut GpPath,
    width: f32,
    top: f32,
    height: f32,
    dark: bool,
    high_contrast_colors: Option<(u32, u32)>,
    scale: f32,
) -> windows::core::Result<()> {
    let (fill, border) = if let Some((background, foreground)) = high_contrast_colors {
        (background, foreground)
    } else if dark {
        (argb(255, 34, 34, 39), argb(255, 52, 52, 59))
    } else {
        (argb(255, 255, 255, 255), argb(255, 222, 225, 232))
    };
    fill_rounded_rect(
        graphics,
        path,
        24.0 * scale,
        top,
        width - 48.0 * scale,
        height,
        12.0 * scale,
        fill,
        border,
        false,
        scale,
        high_contrast_colors.is_none(),
    )
}

unsafe fn fill_rounded_rect(
    graphics: *mut GpGraphics,
    path: &mut *mut GpPath,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
    fill_color: u32,
    border_color: u32,
    rectangle: bool,
    scale: f32,
    gradient_enabled: bool,
) -> windows::core::Result<()> {
    if !(*path).is_null() {
        GdipDeletePath(*path);
    }
    *path = null_mut();
    let mut status = GdipCreatePath(FillModeAlternate, path);
    if status.0 != 0 {
        return Err(status_error());
    }

    if rectangle {
        status = GdipAddPathRectangle(*path, x, y, width, height);
    } else if radius > 0.0 {
        status = GdipAddPathArc(*path, x, y, radius * 2.0, radius * 2.0, 180.0, 90.0);
        if status.0 == 0 {
            status = GdipAddPathArc(
                *path,
                x + width - radius * 2.0,
                y,
                radius * 2.0,
                radius * 2.0,
                270.0,
                90.0,
            );
        }
        if status.0 == 0 {
            status = GdipAddPathArc(
                *path,
                x + width - radius * 2.0,
                y + height - radius * 2.0,
                radius * 2.0,
                radius * 2.0,
                0.0,
                90.0,
            );
        }
        if status.0 == 0 {
            status = GdipAddPathArc(
                *path,
                x,
                y + height - radius * 2.0,
                radius * 2.0,
                radius * 2.0,
                90.0,
                90.0,
            );
        }
        if status.0 == 0 {
            status = GdipClosePathFigure(*path);
        }
    } else {
        status = GdipAddPathRectangle(*path, x, y, width, height);
    }
    if status.0 != 0 {
        return Err(status_error());
    }

    let mut brush: *mut GpSolidFill = null_mut();
    status = GdipCreateSolidFill(fill_color, &mut brush);
    if status.0 != 0 {
        return Err(status_error());
    }
    let mut gradient: *mut GpLineGradient = null_mut();
    let bounds = RectF {
        X: x,
        Y: y,
        Width: width,
        Height: height,
    };
    let gradient_status = if gradient_enabled && !rectangle && border_color != fill_color {
        GdipCreateLineBrushFromRect(
            &bounds,
            fill_color,
            shade_color(fill_color, -5),
            LinearGradientModeVertical,
            WrapModeClamp,
            &mut gradient,
        )
    } else {
        windows::Win32::Graphics::GdiPlus::Status(1)
    };
    status = GdipFillPath(
        graphics,
        if gradient_status.0 == 0 {
            gradient.cast()
        } else {
            brush.cast()
        },
        *path,
    );
    if !gradient.is_null() {
        GdipDeleteBrush(gradient.cast());
    }
    GdipDeleteBrush(brush as *mut GpBrush);
    if status.0 != 0 {
        return Err(status_error());
    }

    if border_color != 0 {
        let mut pen: *mut GpPen = null_mut();
        status = GdipCreatePen1(border_color, scale, UnitPixel, &mut pen);
        if status.0 != 0 {
            return Err(status_error());
        }
        status = GdipDrawPath(graphics, pen, *path);
        GdipDeletePen(pen);
        if status.0 != 0 {
            return Err(status_error());
        }
    }
    Ok(())
}

fn release_dib(memory_dc: HDC, dib: HBITMAP, previous: HGDIOBJ) {
    unsafe {
        SelectObject(memory_dc, previous);
        let _ = DeleteObject(dib);
        let _ = DeleteDC(memory_dc);
    }
}

fn argb(alpha: u8, red: u8, green: u8, blue: u8) -> u32 {
    ((alpha as u32) << 24) | ((red as u32) << 16) | ((green as u32) << 8) | blue as u32
}

fn shade_color(color: u32, amount: i32) -> u32 {
    let channel = |shift: u32| (((color >> shift) & 255u32) as i32 + amount).clamp(0, 255) as u32;
    (color & 0xff00_0000) | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

fn status_error() -> Error {
    Error::new(HRESULT(0x80004005u32 as i32), "GDI+ rendering failed")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_layout::Layout;
    use windows::Win32::Graphics::Gdi::{GdiFlush, GetObjectW, PatBlt, BITMAP, BLACKNESS};

    unsafe fn pixels(frame: &CachedBackdrop) -> &[u32] {
        let mut bitmap = BITMAP::default();
        assert_ne!(
            GetObjectW(
                frame.dib,
                size_of::<BITMAP>() as i32,
                Some((&mut bitmap as *mut BITMAP).cast()),
            ),
            0
        );
        std::slice::from_raw_parts(
            bitmap.bmBits.cast(),
            (bitmap.bmWidth * bitmap.bmHeight.abs()) as usize,
        )
    }

    #[test]
    fn shared_control_buffer_preserves_text_pixels_alpha_and_smaller_control_clipping() {
        use windows::Win32::Foundation::COLORREF;
        use windows::Win32::Graphics::Gdi::{
            DrawTextW, FillRect, GetStockObject, SetBkMode, SetDCBrushColor, SetTextColor,
            DC_BRUSH, DT_SINGLELINE, DT_VCENTER, HBRUSH, TRANSPARENT,
        };
        let _session = GdiPlusSession::start().unwrap();
        for dpi in [96, 120, 144, 192] {
            for logical_width in [37, 1073, 83] {
                let width = logical_width * dpi / 96;
                let height = 68 * dpi / 96;
                let canvas_width = width + 7;
                let key = || BackdropKey {
                    width: canvas_width,
                    height: height + 5,
                    dark: true,
                    contrast: Some((0xff101010, 0xffffffff)),
                    dpi: dpi as u32,
                    scroll: 0,
                    cards: Vec::new(),
                };
                let columns = BackdropColumns {
                    width: canvas_width,
                    edge: 0,
                };
                let reference = create_backdrop(HDC::default(), key(), columns).unwrap();
                let output = create_backdrop(HDC::default(), key(), columns).unwrap();
                let rect = RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                };
                let draw = |dc| unsafe {
                    let _ = SetDCBrushColor(dc, COLORREF(0x00312b25));
                    FillRect(dc, &rect, HBRUSH(GetStockObject(DC_BRUSH).0));
                    SetBkMode(dc, TRANSPARENT);
                    let _ = SetTextColor(dc, COLORREF(0x00f5f5f5));
                    let mut text: Vec<u16> = "04:59".encode_utf16().collect();
                    let mut bounds = rect;
                    DrawTextW(dc, &mut text, &mut bounds, DT_SINGLELINE | DT_VCENTER);
                };
                draw(reference.dc);
                paint_buffered_control(output.dc, rect, draw);
                unsafe {
                    assert!(GdiFlush().as_bool());
                    let expected = pixels(&reference);
                    let actual = pixels(&output);
                    for y in 0..height as usize {
                        for x in 0..width as usize {
                            let index = y * canvas_width as usize + x;
                            assert_eq!(
                                expected[index] & 0x00ffffff,
                                actual[index] & 0x00ffffff,
                                "Control RGB changed at {x},{y}, DPI {dpi}, width {width}"
                            );
                            assert_eq!(actual[index] >> 24, 255);
                        }
                        for x in width as usize..canvas_width as usize {
                            assert_eq!(
                                actual[y * canvas_width as usize + x],
                                expected[y * canvas_width as usize + x]
                            );
                        }
                    }
                    assert_eq!(
                        &actual[height as usize * canvas_width as usize..],
                        &expected[height as usize * canvas_width as usize..]
                    );
                }
            }
        }
        clear_cache();
    }

    #[test]
    fn compact_backdrop_preserves_full_width_pixels_and_child_regions() {
        let _session = GdiPlusSession::start().unwrap();
        for dpi in [96, 120, 144, 192] {
            for logical_width in [520, 781] {
                for (dark, contrast) in [
                    (false, None),
                    (true, None),
                    (true, Some((0xff000000, 0xffffffff))),
                ] {
                    for scroll in [0, 137] {
                        let width = logical_width * dpi as i32 / 96;
                        let height = 700 * dpi as i32 / 96;
                        let key = || BackdropKey {
                            width,
                            height,
                            dark,
                            contrast,
                            dpi,
                            scroll,
                            cards: Layout::new(logical_width, 3, true, true).cards,
                        };
                        let full = BackdropColumns { width, edge: 0 };
                        let reference = create_backdrop(HDC::default(), key(), full).unwrap();
                        let packed = create_backdrop(
                            HDC::default(),
                            key(),
                            BackdropColumns::new(width, dpi),
                        )
                        .unwrap();
                        let output = create_backdrop(HDC::default(), key(), full).unwrap();
                        unsafe {
                            PatBlt(output.dc, 0, 0, width, height, BLACKNESS).unwrap();
                        }
                        draw_cached_backdrop(&packed, output.dc, 0, 0).unwrap();
                        unsafe {
                            assert!(GdiFlush().as_bool());
                        }
                        assert!(
                            unsafe { pixels(&reference) == pixels(&output) },
                            "Backdrop pixels changed: DPI={dpi}, width={width}, dark={dark}, contrast={contrast:?}, scroll={scroll}"
                        );
                        // Exercise child rectangles within and across each atlas boundary.
                        for x in [
                            0,
                            packed.columns.edge - 5,
                            width / 2,
                            width - packed.columns.edge - 5,
                        ] {
                            let region_width = 23.min(width - x);
                            blit_cached(&packed, output.dc, 0, 0, x, 20, region_width, 31).unwrap();
                            unsafe {
                                assert!(GdiFlush().as_bool());
                                let expected = pixels(&reference);
                                let actual = pixels(&output);
                                for y in 0..31usize {
                                    let source = (y + 20) * width as usize + x as usize;
                                    let target = y * width as usize;
                                    assert_eq!(
                                        &expected[source..source + region_width as usize],
                                        &actual[target..target + region_width as usize],
                                    );
                                }
                            }
                            for logical_y in [16, 104, 184] {
                                let x = 48 * dpi as i32 / 96;
                                let y = logical_y * dpi as i32 / 96;
                                let region_width = width - 2 * x;
                                let region_height = 26 * dpi as i32 / 96;
                                assert!(paint_control_scanlines(
                                    &packed,
                                    output.dc,
                                    x,
                                    y,
                                    region_width,
                                    region_height,
                                ));
                                unsafe {
                                    assert!(GdiFlush().as_bool());
                                    let expected = pixels(&reference);
                                    let actual = pixels(&output);
                                    for row in 0..region_height as usize {
                                        for column in 0..region_width as usize {
                                            assert_eq!(
                                                expected[(row + y as usize) * width as usize
                                                    + x as usize
                                                    + column]
                                                    & 0x00ffffff,
                                                actual[row * width as usize + column] & 0x00ffffff,
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
