//! Turning user files into key images.
use super::effects::SIZE;
use image::{imageops::FilterType, DynamicImage, ExtendedColorType, ImageEncoder, RgbaImage};
use windows::core::HSTRING;
use windows::Win32::Foundation::SIZE as Extent;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY};

pub fn encode(rgba: Vec<u8>, width: u32, height: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out).write_image(&rgba, width, height, ExtendedColorType::Rgba8).ok()?;
    Some(out)
}

fn fit(img: DynamicImage) -> Option<Vec<u8>> {
    let img = img.resize(SIZE as u32, SIZE as u32, FilterType::CatmullRom).to_rgba8();
    let (w, h) = img.dimensions();
    encode(img.into_raw(), w, h)
}

/// PNG, JPEG, GIF (first frame) or BMP, scaled to the key while keeping proportions.
pub fn to_png(raw: &[u8]) -> Option<Vec<u8>> {
    fit(image::load_from_memory(raw).ok()?)
}

/// JPEG of the middle square of a picture, filling the whole key.
pub fn cover(raw: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(raw).ok()?;
    let img = img.resize_to_fill(SIZE as u32, SIZE as u32, FilterType::Triangle).to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88).encode_image(&img).ok()?;
    Some(out)
}

/// Large icon Windows shows for the file or folder.
pub fn of_file(path: &str) -> Option<Vec<u8>> {
    const N: i32 = 256;
    let mut bgra = vec![0u8; (N * N * 4) as usize];
    // SAFETY: the bitmap is released, and the buffer has the size described by the header.
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let bitmap = factory.GetImage(Extent { cx: N, cy: N }, SIIGBF_ICONONLY).ok()?;
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: N,
                biHeight: -N,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = GetDC(None);
        let rows = GetDIBits(dc, bitmap, 0, N as u32, Some(bgra.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bitmap.into());
        if rows == 0 {
            return None;
        }
    }
    // Windows returns premultiplied BGRA.
    for p in bgra.chunks_exact_mut(4) {
        p.swap(0, 2);
        if p[3] > 0 {
            for i in 0..3 {
                p[i] = (p[i] as u32 * 255 / p[3] as u32).min(255) as u8;
            }
        }
    }
    fit(RgbaImage::from_raw(N as u32, N as u32, bgra)?.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_proportions() {
        let wide = encode([1u8, 2, 3, 255].repeat(20 * 10), 20, 10).unwrap();
        let out = image::load_from_memory(&to_png(&wide).unwrap()).unwrap();
        assert_eq!((out.width(), out.height()), (144, 72));
        assert!(to_png(b"not an image").is_none());
        let square = image::load_from_memory(&cover(&wide).unwrap()).unwrap();
        assert_eq!((square.width(), square.height()), (144, 144));
    }
}
