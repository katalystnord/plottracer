//! A figure's pixels: decoded from a file, cropped at capture.

use std::path::Path;

/// What one picture may take unpacked, as for a page of a TIFF: 268 million pixels, more than a browser's canvas holds.
/// A file of a few bytes can say it is far larger.
const MAX_BYTES: u64 = 1 << 30;

pub const TOO_LARGE: &str = "the picture is too large";

/// Why a picture this large is not opened; None when it is.
pub fn too_large(width: u64, height: u64) -> Option<String> {
    let most = MAX_BYTES / 4;
    (width.saturating_mul(height) > most).then(|| format!("{TOO_LARGE}: {width} \u{d7} {height} pixels, where PlotTracer opens up to {} million", most / 1_000_000))
}

#[derive(Clone, PartialEq)]
pub struct Raster {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

impl std::fmt::Debug for Raster {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Raster({}x{})", self.width, self.height)
    }
}

impl Raster {
    pub fn decode(bytes: &[u8]) -> Result<Raster, String> {
        if looks_like_svg(bytes) {
            return Raster::from_svg(bytes);
        }
        let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
        let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
        // a camera stores which way is up beside the pixels, and a browser shows the picture that way up
        let up = image::ImageDecoder::orientation(&mut decoder).unwrap_or(image::metadata::Orientation::NoTransforms);
        let (w, h) = image::ImageDecoder::dimensions(&decoder);
        if let Some(why) = too_large(w.into(), h.into()) {
            return Err(why);
        }
        if image::ImageDecoder::total_bytes(&decoder) > MAX_BYTES {
            return Err(TOO_LARGE.into());
        }
        let mut img = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
        img.apply_orientation(up);
        let img = img.into_rgba8();
        let (w, h) = img.dimensions();
        Ok(Raster { rgba: img.into_raw(), width: w as usize, height: h as usize })
    }

    /// What kind of picture these bytes are, for a project that keeps them as they came; None for one the web app
    /// cannot show from its own bytes.
    pub fn mime(bytes: &[u8]) -> Option<&'static str> {
        use image::ImageFormat as F;
        if looks_like_svg(bytes) {
            return Some("image/svg+xml");
        }
        let f = image::guess_format(bytes).ok()?;
        matches!(f, F::Png | F::Jpeg | F::Gif | F::Bmp | F::WebP).then(|| f.to_mime_type())
    }

    pub fn to_png(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let enc = image::codecs::png::PngEncoder::new(&mut out);
        image::ImageEncoder::write_image(enc, &self.rgba, self.width as u32, self.height as u32, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
        Ok(out)
    }

    pub fn open(path: &Path) -> Result<Raster, String> {
        Raster::decode(&std::fs::read(path).map_err(|e| e.to_string())?)
    }

    fn from_svg(bytes: &[u8]) -> Result<Raster, String> {
        let mut opt = resvg::usvg::Options::default();
        opt.fontdb_mut().load_system_fonts();
        // a figure is its own file: it names no other on this computer, as in a browser, where one could be endless
        opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let data = resvg::usvg::ImageHrefResolver::default_data_resolver();
        opt.image_href_resolver.resolve_data = Box::new(move |mime, bytes, opt| {
            let size = image::ImageReader::new(std::io::Cursor::new(bytes.as_slice())).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok());
            if size.is_some_and(|(w, h)| too_large(w.into(), h.into()).is_some()) {
                return None;
            }
            data(mime, bytes, opt)
        });
        let tree = resvg::usvg::Tree::from_data(bytes, &opt).map_err(|e| e.to_string())?;
        let size = tree.size().to_int_size();
        if let Some(why) = too_large(size.width().into(), size.height().into()) {
            return Err(why);
        }
        let mut pix = resvg::tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("The SVG has no size.")?;
        resvg::render(&tree, resvg::tiny_skia::Transform::identity(), &mut pix.as_mut());
        let rgba = pix.pixels().iter().flat_map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
        Ok(Raster { rgba, width: size.width() as usize, height: size.height() as usize })
    }

    /// The part inside the rectangle (whole pixels, held to the image); None when nothing of it is on the image.
    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Option<Raster> {
        let (x1, y1) = (x.saturating_add(w).min(self.width), y.saturating_add(h).min(self.height));
        if x >= x1 || y >= y1 {
            return None;
        }
        let mut rgba = Vec::with_capacity((x1 - x) * (y1 - y) * 4);
        for row in y..y1 {
            rgba.extend_from_slice(&self.rgba[(row * self.width + x) * 4..(row * self.width + x1) * 4]);
        }
        Some(Raster { rgba, width: x1 - x, height: y1 - y })
    }
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]);
    let head = head.trim_start_matches('\u{feff}').trim_start();
    head.starts_with("<svg") || (head.starts_with("<?xml") || head.starts_with("<!")) && head.contains("<svg")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crop_keeps_the_pixels_it_covers() {
        let r = Raster { rgba: (0..3 * 2 * 4).map(|i| i as u8).collect(), width: 3, height: 2 };
        let c = r.crop(1, 1, 9, 9).unwrap();
        assert_eq!((c.width, c.height), (2, 1));
        assert_eq!(c.rgba, (16..24).collect::<Vec<u8>>());
        assert!(r.crop(3, 0, 1, 1).is_none());
    }

    #[test]
    fn an_svg_figure_opens() {
        let r = Raster::decode(b"<svg xmlns='http://www.w3.org/2000/svg' width='4' height='2'><rect width='4' height='2' fill='#ff0000'/></svg>").unwrap();
        assert_eq!((r.width, r.height, &r.rgba[..4]), (4, 2, &[255u8, 0, 0, 255][..]));
    }

    #[test]
    fn a_file_that_is_no_image_is_refused() {
        assert!(Raster::decode(b"not an image").is_err());
    }
}
