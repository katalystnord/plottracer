//! Rust port of `engine/pdfDetect.ts`: paged-document detection by content (magic bytes), not by extension or
//! mime type, so a PDF saved as `figure.png` still opens. Kept free of the renderers.

/// True if these bytes begin with the PDF signature "%PDF" (and hold at least five bytes).
pub fn is_pdf_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= 5 && bytes[0] == 0x25 && bytes[1] == 0x50 && bytes[2] == 0x44 && bytes[3] == 0x46
}

/// True if these bytes begin with a TIFF signature: little-endian "II*\0" or big-endian "MM\0*".
pub fn is_tiff_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    let little = bytes[0] == 0x49 && bytes[1] == 0x49 && bytes[2] == 0x2a && bytes[3] == 0x00;
    let big = bytes[0] == 0x4d && bytes[1] == 0x4d && bytes[2] == 0x00 && bytes[3] == 0x2a;
    little || big
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PagedFormat {
    Pdf,
    Tiff,
}

impl PagedFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            PagedFormat::Pdf => "pdf",
            PagedFormat::Tiff => "tiff",
        }
    }
}

/// The paged-document format of these bytes, or None for a plain raster an image decoder reads directly.
pub fn paged_document_format(bytes: &[u8]) -> Option<PagedFormat> {
    if is_pdf_bytes(bytes) {
        Some(PagedFormat::Pdf)
    } else if is_tiff_bytes(bytes) {
        Some(PagedFormat::Tiff)
    } else {
        None
    }
}
