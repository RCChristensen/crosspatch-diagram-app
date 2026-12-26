//! An editable PNG: the whole drawing can ride inside an exported picture (in a text chunk of the PNG file, compressed and written as plain
//! text), and opening that picture brings the drawing back. The picture still opens in every other program as an ordinary image.
//!
//! This is off unless the person switches it on when exporting, because anyone who gets the picture can read the drawing from it:
//! addresses, VLANs, descriptions and every other detail stored on the devices.

use crate::model::Document;
use base64::Engine;

/// The name of the text chunk the drawing is stored in.
pub const KEYWORD: &str = "Crosspatch drawing";
/// The names the chunk had in older versions (pictures made then still open).
const OLDER_KEYWORDS: [&str; 1] = ["Diagram++ drawing"];

/// The drawing as the text stored in the picture: JSON, compressed, then base64 (so it is plain text, as a PNG text chunk must be).
pub fn pack(doc: &Document) -> Result<String, String> {
    // The copy that is stored leaves out pictures that were deleted from the page, as a saved drawing does.
    let mut d = doc.clone();
    d.prune_unused_images();
    let json = serde_json::to_vec(&d).map_err(|e| e.to_string())?;
    let z = miniz_oxide::deflate::compress_to_vec_zlib(&json, 6);
    Ok(base64::engine::general_purpose::STANDARD.encode(z))
}

/// Read the drawing back out of the text of the chunk. The result is capped, so a picture crafted to unpack into gigabytes is refused.
pub fn unpack_text(text: &str) -> Result<Document, String> {
    let z = base64::engine::general_purpose::STANDARD.decode(text.trim()).map_err(|_| "the drawing inside this picture is damaged".to_string())?;
    let json = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&z, crate::limits::MAX_PART_BYTES as usize).map_err(|_| "the drawing inside this picture is damaged or far larger than any drawing".to_string())?;
    serde_json::from_slice::<Document>(&json).map_err(|e| format!("the drawing inside this picture can't be read: {e}"))
}

/// The drawing inside a PNG file's bytes, or an error saying why there is none.
pub fn unpack(png_bytes: &[u8]) -> Result<Document, String> {
    let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let reader = decoder.read_info().map_err(|e| format!("not a readable PNG picture: {e}"))?;
    let info = reader.info();
    let chunk = info.uncompressed_latin1_text.iter().find(|c| c.keyword == KEYWORD || OLDER_KEYWORDS.contains(&c.keyword.as_str())).ok_or_else(|| "this picture has no drawing inside it (only pictures exported with \"Include the drawing\" switched on do)".to_string())?;
    unpack_text(&chunk.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny_png(text: Option<&str>) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(4, 3, image::Rgba([10, 20, 30, 255]));
        crate::export::encode_png_with(&img, 96.0, text).unwrap()
    }

    #[test]
    fn a_drawing_goes_into_a_png_and_comes_back_and_the_picture_is_still_an_ordinary_image() {
        let doc = Document::sample();
        let packed = pack(&doc).unwrap();
        assert!(packed.is_ascii(), "plain text, as a PNG text chunk needs");
        let bytes = tiny_png(Some(&packed));
        let back = unpack(&bytes).unwrap();
        assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&doc).unwrap(), "the same drawing");
        let img = image::load_from_memory(&bytes).unwrap();
        assert_eq!((img.width(), img.height()), (4, 3), "other programs still show the picture");
    }

    #[test]
    fn a_plain_png_says_it_has_no_drawing_and_damaged_text_is_an_error_not_a_crash() {
        assert!(unpack(&tiny_png(None)).unwrap_err().contains("no drawing"));
        assert!(unpack(b"not a png at all").is_err());
        assert!(unpack_text("!!! not base64 !!!").is_err());
        assert!(unpack_text(&base64::engine::general_purpose::STANDARD.encode(b"plain bytes, not zlib")).is_err());
        let not_a_drawing = base64::engine::general_purpose::STANDARD.encode(miniz_oxide::deflate::compress_to_vec_zlib(b"{\"hello\":1}", 6));
        assert!(unpack_text(&not_a_drawing).is_err());
    }

    #[test]
    fn a_picture_that_unpacks_into_far_too_much_is_refused() {
        // 300 MB of zeros squeezes to a few hundred KB: it must stop at the limit, never be held whole.
        let zeros = vec![0u8; 300 * 1024 * 1024];
        let z = miniz_oxide::deflate::compress_to_vec_zlib(&zeros, 1);
        drop(zeros);
        let text = base64::engine::general_purpose::STANDARD.encode(z);
        assert!(unpack_text(&text).is_err());
    }

    #[test]
    fn a_picture_made_by_an_older_version_with_its_drawing_inside_still_opens() {
        let doc = Document::sample();
        let packed = pack(&doc).unwrap();
        // The same picture, but the chunk has the name the older program gave it.
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, 4, 3);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.add_text_chunk("Diagram++ drawing".to_string(), packed).unwrap();
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[200u8; 4 * 3 * 4]).unwrap();
        }
        let back = unpack(&out).expect("an older picture opens");
        assert_eq!(serde_json::to_string(&back).unwrap(), serde_json::to_string(&doc).unwrap());
        // And a new picture uses the new name, which an older program would not know.
        assert_eq!(KEYWORD, "Crosspatch drawing");
    }
}
