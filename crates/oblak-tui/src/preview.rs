//! Image previews, as terminal blocks.
//!
//! A Slack file is almost always a png or a jpeg, and the terminal in front of the person is
//! a grid of characters. Two pixels fit in one cell: `▀` with the top pixel as the foreground
//! and the bottom as the background, which is why the image is scaled to twice the rows it
//! occupies. Nothing here speaks a terminal's graphics protocol, so the same code draws the
//! same picture everywhere, and a terminal with no colour still gets a shape.
//!
//! Two decoders, not one image library: png and jpeg are what people actually send, and a
//! preview does not need colour management, encoders or animation. Everything is scaled to
//! the cell grid it will be drawn into, so a 6000-pixel photograph costs the same as a small
//! icon.

use std::io::BufReader;
use std::path::Path;

/// The most pixels a preview will decode.
///
/// The largest terminal anybody runs is a few hundred columns by a hundred rows, and a preview
/// spends two pixels on every cell: 300x100 cells is 60,000 pixels drawn. Four million is more than
/// sixty screens' worth, and a Slack thumbnail is well under one megapixel, so this refuses only what
/// no screen could use. Refusing here is the difference between a picture that does not appear and a
/// decode that allocates a hundred megabytes on a machine chosen for its memory.
const MAX_PIXELS: u64 = 4_000_000;

/// Whether an image is larger than a preview could ever draw.
fn over(width: u32, height: u32) -> bool {
    u64::from(width) * u64::from(height) > MAX_PIXELS
}

/// One cell of a preview: the two pixels it stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub top: [u8; 3],
    pub bottom: [u8; 3],
}

/// A preview, as lines of cells. Empty when the file is not an image that can be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Preview {
    pub lines: Vec<Vec<Cell>>,
}

impl Preview {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn width(&self) -> usize {
        self.lines.first().map(|l| l.len()).unwrap_or(0)
    }

    pub fn height(&self) -> usize {
        self.lines.len()
    }
}

/// A decoded image: rows of rgb, tightly packed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgb {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[u8; 3]>,
}

/// Read an image file and turn it into a preview `cols` cells wide and `rows` cells tall.
///
/// `None` when the file is missing or is not an image that can be read: a preview is a
/// courtesy, and a file that will not decode must not take the message row down with it.
pub fn read(path: &Path, cols: u16, rows: u16) -> Option<Preview> {
    if cols == 0 || rows == 0 {
        return None;
    }
    let img = decode(path)?;
    Some(blocks(&img, cols, rows))
}

/// Whether this file is a picture that `read` refuses for its size alone.
///
/// The caller says so in words rather than leaving the row blank, because "no preview" under a
/// photograph reads as a bug. Only the headers are read.
pub fn too_large(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let mut reader = BufReader::new(file);
    if let Ok(header) = png::Decoder::new(&mut reader).read_info() {
        let info = header.info();
        return over(info.width, info.height);
    }
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let mut decoder = jpeg_decoder::Decoder::new(BufReader::new(file));
    if decoder.read_info().is_err() {
        return false;
    }
    decoder
        .info()
        .map(|i| over(i.width.into(), i.height.into()))
        .unwrap_or(false)
}

/// Decode a png or a jpeg. The format is decided by the bytes, not by the file name: a
/// screenshot saved as `.dat` is still a png.
pub fn decode(path: &Path) -> Option<Rgb> {
    let file = std::fs::File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    if png::Decoder::new(&mut reader).read_info().is_ok() {
        let file = std::fs::File::open(path).ok()?;
        return decode_png(BufReader::new(file));
    }
    let file = std::fs::File::open(path).ok()?;
    decode_jpeg(BufReader::new(file))
}

fn decode_png(reader: impl std::io::BufRead + std::io::Seek) -> Option<Rgb> {
    let mut decoder = png::Decoder::new(reader);
    // A photograph is stored in eight bits per channel; a palette or a sixteen-bit file is
    // widened for us rather than refused.
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut png_reader = decoder.read_info().ok()?;
    // The size is known from the header, before the pixel buffer exists.
    let (w, h) = (png_reader.info().width, png_reader.info().height);
    if over(w, h) {
        return None;
    }
    let mut buf = vec![0; png_reader.output_buffer_size()];
    let info = png_reader.next_frame(&mut buf).ok()?;
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Indexed => return None,
    };
    let pixels = buf[..info.buffer_size()]
        .chunks_exact(channels)
        .map(|c| match channels {
            1 => [c[0], c[0], c[0]],
            2 => [c[0], c[0], c[0]],
            4 => [c[0], c[1], c[2]],
            _ => [c[0], c[1], c[2]],
        })
        .collect();
    Some(Rgb {
        width: info.width,
        height: info.height,
        pixels,
    })
}

fn decode_jpeg(reader: impl std::io::BufRead) -> Option<Rgb> {
    let mut decoder = jpeg_decoder::Decoder::new(reader);
    // The dimensions come from the header, before the decoder allocates anything: six megabytes of
    // jpeg is not a six-megabyte picture.
    if decoder.read_info().is_ok() {
        if let Some(info) = decoder.info() {
            if over(info.width.into(), info.height.into()) {
                return None;
            }
        }
    }
    let pixels = decoder.decode().ok()?;
    let info = decoder.info()?;
    let (w, h) = (info.width as u32, info.height as u32);
    let rgb = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => {
            pixels.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
        }
        jpeg_decoder::PixelFormat::L8 => pixels.iter().map(|g| [*g, *g, *g]).collect(),
        jpeg_decoder::PixelFormat::L16 => pixels
            .chunks_exact(2)
            .map(|c| {
                let g = c[0];
                [g, g, g]
            })
            .collect(),
        _ => return None,
    };
    Some(Rgb {
        width: w,
        height: h,
        pixels: rgb,
    })
}

/// The image as cells, from an image already in memory: the half that can be tested
/// without a file on disk.
pub fn blocks(img: &Rgb, cols: u16, rows: u16) -> Preview {
    if cols == 0 || rows == 0 || img.width == 0 || img.height == 0 {
        return Preview::default();
    }
    let wide = cols as u32;
    let tall = rows as u32 * 2;
    let small = scale(img, wide, tall);
    let mut lines = Vec::with_capacity(rows as usize);
    for row in 0..tall / 2 {
        let mut line = Vec::with_capacity(cols as usize);
        for col in 0..wide {
            let top = small[(row * 2) as usize * wide as usize + col as usize];
            let bottom = small[(row * 2 + 1) as usize * wide as usize + col as usize];
            line.push(Cell { top, bottom });
        }
        lines.push(line);
    }
    Preview { lines }
}

/// Scale to exactly this many pixels with a box average, which keeps a photograph's colours
/// instead of dropping rows and columns the way nearest-neighbour does. Each target pixel
/// averages the source pixels it covers, so a downscale by ten is still the picture.
fn scale(img: &Rgb, wide: u32, tall: u32) -> Vec<[u8; 3]> {
    let mut out = Vec::with_capacity((wide * tall) as usize);
    for ty in 0..tall {
        let y0 = (ty as u64 * img.height as u64 / tall as u64) as u32;
        let y1 = (((ty + 1) as u64 * img.height as u64 / tall as u64) as u32).max(y0 + 1);
        for tx in 0..wide {
            let x0 = (tx as u64 * img.width as u64 / wide as u64) as u32;
            let x1 = (((tx + 1) as u64 * img.width as u64 / wide as u64) as u32).max(x0 + 1);
            let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
            for y in y0..y1.min(img.height) {
                for x in x0..x1.min(img.width) {
                    let p = img.pixels[(y * img.width + x) as usize];
                    r += p[0] as u64;
                    g += p[1] as u64;
                    b += p[2] as u64;
                    n += 1;
                }
            }
            let n = n.max(1);
            out.push([(r / n) as u8, (g / n) as u8, (b / n) as u8]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("oblak-prev-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("temp dir");
        p
    }

    fn four_colours() -> Rgb {
        // 2x2: red, green / blue, white.
        Rgb {
            width: 2,
            height: 2,
            pixels: vec![[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 255]],
        }
    }

    // One cell is two pixels: the top as the foreground, the bottom as the background, and
    // a 2x2 image is one cell wide and one tall.
    #[test]
    fn a_preview_is_two_pixels_to_a_cell() {
        let preview = blocks(&four_colours(), 2, 1);
        assert_eq!(preview.height(), 1);
        assert_eq!(preview.width(), 2);
        assert_eq!(preview.lines[0][0].top, [255, 0, 0]);
        assert_eq!(preview.lines[0][0].bottom, [0, 0, 255]);
        assert_eq!(preview.lines[0][1].top, [0, 255, 0]);
        assert_eq!(preview.lines[0][1].bottom, [255, 255, 255]);
    }

    // A png written to disk decodes, and the colours survive the round trip: the top-left
    // cell is the top-left colour, not a neighbour's.
    #[test]
    fn a_png_on_disk_reads_with_its_colours() {
        let d = dir("png");
        let path = d.join("two.png");
        {
            let file = std::fs::File::create(&path).expect("create");
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 2, 2);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().expect("header");
            let mut data = Vec::new();
            for p in four_colours().pixels {
                data.extend_from_slice(&p);
            }
            writer.write_image_data(&data).expect("data");
        }
        let preview = read(&path, 2, 1).expect("a preview");
        assert_eq!(preview.width(), 2);
        assert_eq!(preview.lines[0][0].top, [255, 0, 0]);
        assert_eq!(preview.lines[0][0].bottom, [0, 0, 255]);
    }

    // A file that is not an image, a file that is not there, and a grid of no cells all
    // give nothing rather than an error.
    #[test]
    fn what_cannot_be_read_gives_nothing() {
        let d = dir("junk");
        let not_image = d.join("notes.txt");
        std::fs::write(&not_image, b"this is not a picture").expect("write");
        assert!(read(&not_image, 4, 2).is_none());
        assert!(read(&d.join("missing.png"), 4, 2).is_none());
        assert!(blocks(&four_colours(), 0, 2).is_empty());
        assert!(blocks(&four_colours(), 4, 0).is_empty());
    }

    // Scaling averages rather than drops: a four-pixel image scaled down to one pixel is
    // the average of all four, so a photograph does not turn into whichever pixel happened
    // to be in the corner.
    #[test]
    fn scaling_averages_the_pixels_it_covers() {
        let small = scale(&four_colours(), 1, 1);
        assert_eq!(small.len(), 1);
        // Red, green, blue and white average to grey: (255+255)/4 on every channel.
        assert_eq!(small[0], [127, 127, 127]);
    }

    // A picture no screen could use is refused before anything is allocated. The line is four
    // megapixels: sixty screens' worth of cells, and many times the largest thumbnail Slack serves.
    #[test]
    fn a_picture_too_large_to_draw_is_refused() {
        assert!(!over(300, 200), "a terminal-sized preview is fine");
        assert!(!over(2000, 2000), "four megapixels is the line, not over it");
        assert!(over(2001, 2000));
        assert!(over(6000, 4000), "a photograph is refused");
        assert!(over(60000, 40000), "and so is one that would be a gigabyte");
    }
}
