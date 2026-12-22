//! A figure's pixels as the models are given them.

use std::borrow::Cow;

#[derive(Clone, Copy)]
pub struct Picture<'a> {
    /// RGBA, row by row.
    pub data: &'a [u8],
    pub width: usize,
    pub height: usize,
}

impl<'a> Picture<'a> {
    /// None when the size and the pixels disagree, or there are none.
    pub fn new(data: &'a [u8], width: usize, height: usize) -> Option<Picture<'a>> {
        (width > 0 && height > 0 && width.checked_mul(height)?.checked_mul(4)? == data.len()).then_some(Picture { data, width, height })
    }

    /// The pixels as a browser canvas hands them on. A canvas keeps color multiplied by alpha, so a clear pixel
    /// comes out black and a half-clear one is rounded twice; the models of today's app are fed through one.
    pub fn as_canvas(&self) -> Cow<'a, [u8]> {
        if self.data.chunks_exact(4).all(|p| p[3] == 255) {
            return Cow::Borrowed(self.data);
        }
        let mut out = self.data.to_vec();
        for p in out.chunks_exact_mut(4) {
            let a = p[3] as u32;
            if a == 255 {
                continue;
            }
            for c in &mut p[..3] {
                let held = (*c as u32 * a + 127) / 255;
                *c = if a == 0 { 0 } else { ((held * 255 + a / 2) / a).min(255) as u8 };
            }
        }
        Cow::Owned(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clear_pixel_is_black_and_an_opaque_one_is_kept() {
        let data = [200, 100, 50, 0, 200, 100, 50, 255];
        assert_eq!(&*Picture::new(&data, 2, 1).unwrap().as_canvas(), &[0, 0, 0, 0, 200, 100, 50, 255]);
    }

    #[test]
    fn a_size_that_does_not_match_the_pixels_is_no_picture() {
        assert!(Picture::new(&[0; 8], 3, 1).is_none());
        assert!(Picture::new(&[], 0, 0).is_none());
        assert!(Picture::new(&[0; 8], usize::MAX, 2).is_none());
    }
}
