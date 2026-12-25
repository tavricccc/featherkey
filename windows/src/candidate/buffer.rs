use windows::{core::Result, Win32::Graphics::Gdi::*};

/// A premultiplied BGRA DIB section selected into a memory DC.
pub(crate) struct Buffer {
    pub(crate) dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub(crate) width: i32,
    pub(crate) height: i32,
}
impl Buffer {
    pub(crate) unsafe fn new(width: i32, height: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0)?;
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bitmap.into());
        Ok(Self {
            dc,
            bitmap,
            old,
            bits: pixels.cast(),
            width,
            height,
        })
    }
    pub(crate) fn pixels(&self) -> &[u32] {
        // SAFETY: The selected 32-bit DIB owns one initialized pixel per cell while borrowed.
        unsafe { std::slice::from_raw_parts(self.bits, (self.width * self.height) as usize) }
    }
    pub(crate) fn pixels_mut(&mut self) -> &mut [u32] {
        // SAFETY: The DIB has width * height pixels and this borrow excludes other access.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height) as usize) }
    }
}
impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: Restore the old object before freeing the owned DC and bitmap.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}
