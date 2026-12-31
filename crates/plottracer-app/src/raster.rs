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

impl AsRef<[u8]> for Raster {
    fn as_ref(&self) -> &[u8] {
        &self.rgba
    }
}

impl Raster {
    /// The picture in a file. One with a clear background lies on white paper from here on: its hidden pixels are often
    /// black, and black print on them could not be read.
    pub fn decode(bytes: &[u8]) -> Result<Raster, String> {
        let mut r = Raster::unpack(bytes)?;
        for p in r.rgba.chunks_exact_mut(4).filter(|p| p[3] != 255) {
            let a = u32::from(p[3]);
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * a + 255 * (255 - a) + 127) / 255) as u8;
            }
            p[3] = 255;
        }
        Ok(r)
    }

    /// Its pixels as the file has them.
    fn unpack(bytes: &[u8]) -> Result<Raster, String> {
        if looks_like_svg(bytes) {
            return Raster::from_svg(bytes);
        }
        if is_jpeg2000(bytes) {
            return Raster::from_jpeg2000(bytes);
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

    fn from_jpeg2000(bytes: &[u8]) -> Result<Raster, String> {
        use hayro_jpeg2000::{ColorSpace, DecodeSettings, DecoderContext, Image};
        let picture = Image::new(bytes, &DecodeSettings::default()).map_err(|e| e.to_string())?;
        let (w, h) = (picture.width(), picture.height());
        if let Some(why) = too_large(w.into(), h.into()) {
            return Err(why);
        }
        // every color plane is unpacked as a sheet of its own, four bytes a pixel
        if u64::from(w) * u64::from(h) * planes_of_jpeg2000(bytes) * 4 > 2 * MAX_BYTES {
            return Err(TOO_LARGE.into());
        }
        // the letters at 16 of a color profile say what its numbers are
        let lab = matches!(picture.color_space(), ColorSpace::Icc { profile, .. } if profile.get(16..20) == Some(b"Lab "));
        if lab {
            return Err("its colors are written as Lab, which PlotTracer does not read".into());
        }
        let mut context = DecoderContext::default();
        let data = picture.decode(&mut context).map_err(|e| e.to_string())?.data_u8().map_err(|_| "it was stopped")?;
        let (n, pixels) = (usize::from(picture.color_space().num_channels()) + usize::from(picture.has_alpha()), w as usize * h as usize);
        if n == 0 || data.len() != n * pixels {
            return Err("its color planes do not fit together".into());
        }
        let ink = |c: u8, k: u8| ((255 - u16::from(c)) * (255 - u16::from(k)) / 255) as u8;
        let rgba = data
            .chunks_exact(n)
            .flat_map(|p| {
                let alpha = if picture.has_alpha() { p[n - 1] } else { 255 };
                match (picture.color_space(), n - usize::from(picture.has_alpha())) {
                    (ColorSpace::CMYK | ColorSpace::Icc { .. }, 4) => [ink(p[0], p[3]), ink(p[1], p[3]), ink(p[2], p[3]), alpha],
                    (_, 3..) => [p[0], p[1], p[2], alpha],
                    _ => [p[0], p[0], p[0], alpha],
                }
            })
            .collect();
        Ok(Raster { rgba, width: w as usize, height: h as usize })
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

    /// An SVG nests as deep as it likes and is walked into, so it is drawn on a stack of its own.
    #[cfg(not(target_arch = "wasm32"))]
    fn from_svg(bytes: &[u8]) -> Result<Raster, String> {
        std::thread::scope(|s| {
            let draw = std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(s, || Raster::draw_svg(bytes)).map_err(|e| e.to_string())?;
            draw.join().map_err(|_| "The SVG could not be drawn.".to_string())?
        })
    }

    #[cfg(target_arch = "wasm32")]
    fn from_svg(bytes: &[u8]) -> Result<Raster, String> {
        Raster::draw_svg(bytes)
    }

    fn draw_svg(bytes: &[u8]) -> Result<Raster, String> {
        let mut opt = resvg::usvg::Options::default();
        opt.fontdb_mut().load_system_fonts();
        // a figure is its own file: it names no other on this computer, as in a browser, where one could be endless
        opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let data = resvg::usvg::ImageHrefResolver::default_data_resolver();
        opt.image_href_resolver.resolve_data = Box::new(move |mime, bytes, opt| {
            // packed SVG says nothing of the size it unpacks to
            if bytes.starts_with(&[0x1f, 0x8b]) {
                return None;
            }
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
        let layers = Layers::of(tree.root(), f64::from(size.width()) * f64::from(size.height()));
        if layers.at_once * 4.0 > 2.0 * MAX_BYTES as f64 || layers.in_all > MOST_LAYER_PIXELS {
            return Err(format!("{TOO_LARGE}: its layers"));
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

/// What an SVG draws its layers on, all told: about a thousand full ones of a large figure.
const MOST_LAYER_PIXELS: f64 = 3e10;

/// Every group that is faded, clipped, masked or filtered is drawn on a sheet of its own, up to five times the figure
/// each way (resvg's own limit); those inside one another are there at the same time.
#[derive(Default)]
struct Layers {
    at_once: f64,
    in_all: f64,
}

impl Layers {
    fn of(g: &resvg::usvg::Group, figure: f64) -> Layers {
        let mut l = Layers::default();
        let mut inside = |g: &resvg::usvg::Group| {
            let i = Layers::of(g, figure);
            l.at_once = l.at_once.max(i.at_once);
            l.in_all += i.in_all;
        };
        for n in g.children() {
            match n {
                resvg::usvg::Node::Group(g) => inside(g),
                resvg::usvg::Node::Text(t) => inside(t.flattened()),
                resvg::usvg::Node::Image(i) => {
                    if let resvg::usvg::ImageKind::SVG(t) = i.kind() {
                        inside(t.root());
                    }
                }
                resvg::usvg::Node::Path(_) => {}
            }
        }
        if let Some(m) = g.mask() {
            inside(m.root());
        }
        if g.should_isolate() {
            let b = g.abs_layer_bounding_box();
            let one = (f64::from(b.width()) * f64::from(b.height())).min(25.0 * figure);
            // the sheet, and one more for a clip, a mask and every step of a filter
            let steps: usize = g.filters().iter().map(|f| f.primitives().len() + 1).sum();
            let own = one * (1 + usize::from(g.clip_path().is_some()) + usize::from(g.mask().is_some()) + steps) as f64;
            l.at_once += own;
            l.in_all += own;
        }
        l
    }
}

/// How many color planes a JPEG 2000 file says it has, after the size of its picture.
fn planes_of_jpeg2000(bytes: &[u8]) -> u64 {
    let start = bytes.windows(4).position(|w| w == [0xff, 0x4f, 0xff, 0x51]);
    start.and_then(|s| bytes.get(s + 40..s + 42)).map_or(1, |n| u64::from(u16::from_be_bytes([n[0], n[1]])))
}

/// A JPEG 2000 file, or the bare stream inside one.
fn is_jpeg2000(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\0\0\0\x0cjP  ") || bytes.starts_with(&[0xff, 0x4f, 0xff, 0x51])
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
    fn a_clear_background_is_white_paper() {
        let clear = Raster { rgba: vec![0, 0, 0, 0, 0, 0, 0, 255, 200, 0, 0, 128, 9, 8, 7, 255], width: 2, height: 2 };
        let r = Raster::decode(&clear.to_png().unwrap()).unwrap();
        assert_eq!(r.rgba, [255, 255, 255, 255, 0, 0, 0, 255, 227, 127, 127, 255, 9, 8, 7, 255]);
    }

    #[test]
    fn a_crop_keeps_the_pixels_it_covers() {
        let r = Raster { rgba: (0..3 * 2 * 4).map(|i| i as u8).collect(), width: 3, height: 2 };
        let c = r.crop(1, 1, 9, 9).unwrap();
        assert_eq!((c.width, c.height), (2, 1));
        assert_eq!(c.rgba, (16..24).collect::<Vec<u8>>());
        assert!(r.crop(3, 0, 1, 1).is_none());
    }

    #[test]
    fn a_jpeg_2000_picture_opens_as_the_same_pixels() {
        let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/jpeg2000");
        let open = |n: &str| Raster::open(&at.join(n)).unwrap();
        let png = open("lines.png");
        assert!(open("lines.jp2").rgba == png.rgba);
        assert_eq!(Raster::mime(&std::fs::read(at.join("lines.jp2")).unwrap()), None, "a project keeps it as a PNG");
        let off = |r: &Raster, of: &dyn Fn(&[u8]) -> u8| {
            assert_eq!((r.width, r.height), (png.width, png.height));
            r.rgba.chunks(4).zip(png.rgba.chunks(4)).map(|(a, b)| f64::from(a[0].abs_diff(of(b)))).sum::<f64>() / (r.width * r.height) as f64
        };
        let grey = |p: &[u8]| (0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2])).round() as u8;
        assert!(off(&open("grey.j2k"), &grey) < 0.6);
        assert!(off(&open("lossy.jp2"), &|p| p[0]) < 3.0);
        let clear = Raster::unpack(&std::fs::read(at.join("alpha.jp2")).unwrap()).unwrap();
        assert!(clear.rgba.chunks(4).any(|p| p[3] == 0) && clear.rgba.chunks(4).zip(png.rgba.chunks(4)).all(|(a, b)| a[..3] == b[..3]));
    }

    #[test]
    fn a_jpeg_2000_with_many_planes_is_refused_before_it_is_unpacked() {
        let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/jpeg2000/grey.j2k");
        let mut bytes = std::fs::read(at).unwrap();
        assert_eq!(planes_of_jpeg2000(&bytes), 1);
        // 16000 by 16000 in one tile, and 200 planes of it: 200 GB
        for (at, v) in [(8, 16000u32), (12, 16000), (24, 16000), (28, 16000)] {
            bytes[at..at + 4].copy_from_slice(&v.to_be_bytes());
        }
        let plane = bytes[42..45].to_vec();
        bytes[40..42].copy_from_slice(&200u16.to_be_bytes());
        bytes[4..6].copy_from_slice(&(38 + 3 * 200u16).to_be_bytes());
        bytes.splice(42..45, plane.repeat(200));
        let r = Raster::decode(&bytes);
        assert_eq!(r.err().as_deref(), Some(TOO_LARGE));
    }

    #[test]
    fn a_cmyk_jpeg_2000_with_a_profile_has_white_paper() {
        let at = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/jpeg2000/cmyk-profile.jp2");
        let r = Raster::open(&at).unwrap();
        let at = |x: usize, y: usize| r.rgba[(y * r.width + x) * 4..][..4].to_vec();
        assert_eq!(at(2, 2), [255, 255, 255, 255], "the paper");
        assert_eq!(at(20, 16), [0, 255, 255, 255], "a line in cyan");
        assert_eq!(at(20, 24), [0, 0, 0, 255], "a line in black");
    }

    #[test]
    fn an_svg_figure_opens() {
        let r = Raster::decode(b"<svg xmlns='http://www.w3.org/2000/svg' width='4' height='2'><rect width='4' height='2' fill='#ff0000'/></svg>").unwrap();
        assert_eq!((r.width, r.height, &r.rgba[..4]), (4, 2, &[255u8, 0, 0, 255][..]));
    }

    #[test]
    fn an_svg_of_layers_in_layers_is_refused_and_a_deep_one_is_drawn() {
        let svg = |n: usize, g: &str, side: usize| format!("<svg xmlns='http://www.w3.org/2000/svg' width='{side}' height='{side}'>{}<rect width='{side}' height='{side}' fill='#ff0000'/>{}</svg>", g.repeat(n), "</g>".repeat(n));
        let r = Raster::decode(svg(12, "<g opacity='0.99'>", 8000).as_bytes());
        assert!(r.as_ref().is_err_and(|e| e.contains("layers")), "{r:?}");
        let r = Raster::decode(svg(900, "<g id='a'>", 4).as_bytes()).unwrap();
        assert_eq!(&r.rgba[..4], &[255u8, 0, 0, 255][..]);
        let r = Raster::unpack(svg(3, "<g opacity='0.5'>", 400).as_bytes()).unwrap();
        assert!((30..34).contains(&r.rgba[3]), "faded three times: {}", r.rgba[3]);
    }

    #[test]
    fn a_packed_svg_inside_an_svg_is_left_out() {
        // a red rectangle of 4 by 2, packed
        let packed = "H4sIAAAAAAAC/23MSQ6AIAxA0as0cdEdJerKAJdRpgSHQGM9vrh3/X+eaXeEZy9Hs5iYr4VIRJRM6qyRRq019QNB8sbJ4oyQfI6JLY7oTPUr/yYIuRSLQwhd0EjOfIx7AUJlph9uAAAA";
        let r = Raster::unpack(format!("<svg xmlns='http://www.w3.org/2000/svg' width='4' height='2'><image width='4' height='2' href='data:image/svg+xml;base64,{packed}'/></svg>").as_bytes()).unwrap();
        assert_eq!(r.rgba[3], 0);
    }

    #[test]
    fn a_file_that_is_no_image_is_refused() {
        assert!(Raster::decode(b"not an image").is_err());
    }
}
