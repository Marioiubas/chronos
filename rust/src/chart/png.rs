//! A minimal PNG writer, and a reader for exactly what it writes (ADR-0042).
//!
//! The writer produces an 8-bit RGB PNG (color type 2, no interlace) whose scanlines all use filter 0, packed in a
//! zlib stream of stored (uncompressed) DEFLATE blocks with an Adler-32 trailer, split over IDAT chunks, every chunk
//! with its CRC-32. Stored blocks keep the encoder short and easy to check by hand, at the cost of size: a 1100 by 560
//! chart takes about 1.8 MB, against tens of kilobytes from Java's compressing writer.
//!
//! The reader accepts only that form (anything else is refused, not guessed at); it is how `verify-evidence` checks a
//! chart's size and pixels without trusting the file. Every size is computed with checked arithmetic and bounded
//! before anything is allocated.

use super::raster::{check_size, Canvas};
use crate::error::{argument, Result};

/// The eight bytes every PNG starts with.
pub const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
/// The most bytes one stored DEFLATE block holds.
pub const MAX_STORED_BLOCK: usize = 65_535;
/// IDAT chunk payload size the writer uses: 1 MiB.
pub const IDAT_CHUNK: usize = 1 << 20;
/// The largest chunk the reader accepts: the PNG limit is 2^31 - 1, ours is far below it.
pub const MAX_CHUNK: usize = 64 << 20;

/// The CRC-32 table (IEEE 802.3, reflected polynomial 0xEDB88320), as the PNG specification's sample code builds it.
const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
};

/// The CRC-32 of a PNG chunk's type and data.
pub fn crc32(parts: &[&[u8]]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for part in parts {
        for byte in *part {
            c = CRC_TABLE[((c ^ u32::from(*byte)) & 0xff) as usize] ^ (c >> 8);
        }
    }
    c ^ 0xFFFF_FFFF
}

/// zlib's Adler-32 of `bytes` (RFC 1950).
pub fn adler32(bytes: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let (mut a, mut b) = (1u32, 0u32);
    // 5552 bytes is the most that can be summed before `b` could overflow 32 bits (zlib's NMAX).
    for block in bytes.chunks(5552) {
        for byte in block {
            a += u32::from(*byte);
            b += a;
        }
        a %= MOD;
        b %= MOD;
    }
    (b << 16) | a
}

/// The PNG of a canvas, with the default block and chunk sizes.
pub fn encode(canvas: &Canvas) -> Result<Vec<u8>> {
    encode_rgb(
        canvas.width(),
        canvas.height(),
        canvas.pixels(),
        MAX_STORED_BLOCK,
        IDAT_CHUNK,
    )
}

/// The PNG of `width` by `height` RGB pixels, with stored blocks of at most `block` bytes (1 to 65535) and IDAT chunks
/// of at most `chunk` bytes (at least 1). Small sizes exist to test block and chunk boundaries.
pub fn encode_rgb(
    width: u32,
    height: u32,
    rgb: &[u8],
    block: usize,
    chunk: usize,
) -> Result<Vec<u8>> {
    check_size(width, height)?;
    if !(1..=MAX_STORED_BLOCK).contains(&block) || chunk == 0 {
        return argument(format!(
            "Stored blocks hold 1 to {MAX_STORED_BLOCK} bytes and chunks at least 1"
        ));
    }
    let row = (width as usize).checked_mul(3).ok_or_else(too_large)?;
    let expected = row.checked_mul(height as usize).ok_or_else(too_large)?;
    if rgb.len() != expected {
        return argument(format!(
            "{width}x{height} RGB pixels take {expected} bytes, not {}",
            rgb.len()
        ));
    }
    // The filtered image: a 0 (filter "none") before each row.
    let raw_len = (row + 1)
        .checked_mul(height as usize)
        .ok_or_else(too_large)?;
    let mut raw = Vec::with_capacity(raw_len);
    for line in rgb.chunks(row) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let blocks = raw.len().div_ceil(block).max(1);
    let zlib_len = blocks
        .checked_mul(5)
        .and_then(|headers| headers.checked_add(raw.len()))
        .and_then(|n| n.checked_add(6))
        .ok_or_else(too_large)?;
    let mut zlib = Vec::with_capacity(zlib_len);
    // CMF 0x78: deflate with a 32K window; FLG 0x01: no dictionary, fastest level, and 0x7801 is a multiple of 31.
    zlib.extend_from_slice(&[0x78, 0x01]);
    let mut pieces = raw.chunks(block).peekable();
    while let Some(piece) = pieces.next() {
        let last = pieces.peek().is_none();
        let length = piece.len() as u16;
        zlib.push(u8::from(last)); // BFINAL, and BTYPE 00 (stored)
        zlib.extend_from_slice(&length.to_le_bytes());
        zlib.extend_from_slice(&(!length).to_le_bytes());
        zlib.extend_from_slice(piece);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut png = Vec::with_capacity(zlib.len() + 64 + zlib.len() / chunk * 12);
    png.extend_from_slice(&SIGNATURE);
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]); // depth 8, RGB, deflate, filters of method 0, no interlace
    write_chunk(&mut png, b"IHDR", &header);
    for piece in zlib.chunks(chunk) {
        write_chunk(&mut png, b"IDAT", piece);
    }
    write_chunk(&mut png, b"IEND", &[]);
    Ok(png)
}

fn write_chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend_from_slice(&(data.len() as u32).to_be_bytes());
    png.extend_from_slice(kind);
    png.extend_from_slice(data);
    png.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
}

fn too_large() -> crate::error::Error {
    crate::error::Error::Argument("The image is too large".into())
}

/// An image read back: its size and RGB bytes, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// Reads a PNG of the form [`encode_rgb`] writes: the signature, IHDR, one or more consecutive IDAT chunks, IEND,
/// every CRC right; a zlib stream of stored blocks whose Adler-32 matches; filter 0 on every row; nothing after IEND.
pub fn decode(png: &[u8]) -> Result<Decoded> {
    let mut rest = png
        .strip_prefix(&SIGNATURE)
        .ok_or_else(|| refuse("the PNG signature is missing"))?;
    let mut chunks = Vec::new();
    while !rest.is_empty() {
        if rest.len() < 12 {
            return Err(refuse("a chunk is cut short"));
        }
        let length = u32::from_be_bytes([rest[0], rest[1], rest[2], rest[3]]) as usize;
        if length > MAX_CHUNK || rest.len() < 12 + length {
            return Err(refuse("a chunk is longer than the file or the limit"));
        }
        let kind: [u8; 4] = [rest[4], rest[5], rest[6], rest[7]];
        let data = &rest[8..8 + length];
        let stored = u32::from_be_bytes([
            rest[8 + length],
            rest[9 + length],
            rest[10 + length],
            rest[11 + length],
        ]);
        if crc32(&[&kind, data]) != stored {
            return Err(refuse(&format!(
                "the CRC of a {} chunk is wrong",
                String::from_utf8_lossy(&kind)
            )));
        }
        chunks.push((kind, data));
        rest = &rest[12 + length..];
    }
    let kinds: Vec<&[u8; 4]> = chunks.iter().map(|(kind, _)| kind).collect();
    let idats = kinds.len().saturating_sub(2);
    if kinds.len() < 3
        || kinds[0] != b"IHDR"
        || kinds[kinds.len() - 1] != b"IEND"
        || !kinds[1..1 + idats].iter().all(|kind| *kind == b"IDAT")
        || !chunks[kinds.len() - 1].1.is_empty()
    {
        return Err(refuse(
            "expected IHDR, IDAT chunks, and an empty IEND, in that order",
        ));
    }
    let header = chunks[0].1;
    if header.len() != 13 {
        return Err(refuse("IHDR must hold 13 bytes"));
    }
    let width = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
    let height = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
    if header[8..] != [8, 2, 0, 0, 0] {
        return Err(refuse("only 8-bit RGB without interlace is read"));
    }
    check_size(width, height)?;
    let row = width as usize * 3;
    let raw_len = (row + 1) * height as usize;
    let zlib: Vec<u8> = chunks[1..1 + idats]
        .iter()
        .flat_map(|(_, data)| data.iter().copied())
        .collect();
    let raw = inflate_stored(&zlib, raw_len)?;
    let mut rgb = Vec::with_capacity(row * height as usize);
    for line in raw.chunks(row + 1) {
        if line[0] != 0 {
            return Err(refuse("only filter 0 is read"));
        }
        rgb.extend_from_slice(&line[1..]);
    }
    Ok(Decoded { width, height, rgb })
}

/// The bytes of a zlib stream of stored blocks, which must come to exactly `expected` bytes.
fn inflate_stored(zlib: &[u8], expected: usize) -> Result<Vec<u8>> {
    if zlib.len() < 6 || zlib[0] != 0x78 || (u16::from(zlib[0]) << 8 | u16::from(zlib[1])) % 31 != 0
    {
        return Err(refuse("not a zlib stream"));
    }
    if zlib[1] & 0x20 != 0 {
        return Err(refuse("a preset dictionary is not read"));
    }
    let mut out = Vec::with_capacity(expected);
    let mut at = 2;
    loop {
        let flags = *zlib
            .get(at)
            .ok_or_else(|| refuse("the DEFLATE stream ends early"))?;
        if flags & 0b110 != 0 || flags & !0b111 != 0 {
            return Err(refuse("only stored DEFLATE blocks are read"));
        }
        let lengths = zlib
            .get(at + 1..at + 5)
            .ok_or_else(|| refuse("a stored block header is cut short"))?;
        let length = u16::from_le_bytes([lengths[0], lengths[1]]);
        if !length != u16::from_le_bytes([lengths[2], lengths[3]]) {
            return Err(refuse(
                "a stored block's length and its complement disagree",
            ));
        }
        let data = zlib
            .get(at + 5..at + 5 + length as usize)
            .ok_or_else(|| refuse("a stored block is cut short"))?;
        if out.len() + data.len() > expected {
            return Err(refuse("the image data is longer than its size says"));
        }
        out.extend_from_slice(data);
        at += 5 + length as usize;
        if flags & 1 == 1 {
            break;
        }
    }
    let trailer = zlib
        .get(at..)
        .filter(|t| t.len() == 4)
        .ok_or_else(|| refuse("the Adler-32 trailer is missing"))?;
    if u32::from_be_bytes([trailer[0], trailer[1], trailer[2], trailer[3]]) != adler32(&out) {
        return Err(refuse("the Adler-32 checksum is wrong"));
    }
    if out.len() != expected {
        return Err(refuse("the image data is shorter than its size says"));
    }
    Ok(out)
}

fn refuse(why: &str) -> crate::error::Error {
    crate::error::Error::Argument(format!("Not a PNG this program reads: {why}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::palette::{Rgb, WHITE};

    fn sample(width: u32, height: u32) -> Vec<u8> {
        (0..width * height * 3)
            .map(|i| (i * 31 % 251) as u8)
            .collect()
    }

    #[test]
    fn checksums_match_their_definitions() {
        // The CRC-32 check value, and zlib's Adler-32 example.
        assert_eq!(crc32(&[b"123456789"]), 0xCBF4_3926);
        assert_eq!(crc32(&[b"1234", b"56789"]), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        assert_eq!(adler32(b""), 1);
        // Long input crosses the 5552-byte reduction; the result matches the direct definition.
        let long: Vec<u8> = (0..20_000u32).map(|i| 255 - (i % 256) as u8).collect();
        let (mut a, mut b) = (1u64, 0u64);
        for byte in &long {
            a = (a + u64::from(*byte)) % 65_521;
            b = (b + a) % 65_521;
        }
        assert_eq!(adler32(&long), ((b << 16) | a) as u32);
        // IEND's CRC is the same in every PNG.
        assert_eq!(crc32(&[b"IEND"]), 0xAE42_6082);
    }

    #[test]
    fn a_tiny_image_has_the_exact_expected_bytes() {
        let png = encode_rgb(1, 1, &[0xFF, 0x00, 0x00], MAX_STORED_BLOCK, IDAT_CHUNK).unwrap();
        let raw = [0u8, 0xFF, 0x00, 0x00];
        let mut expected = SIGNATURE.to_vec();
        let header = [0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0];
        expected.extend_from_slice(&13u32.to_be_bytes());
        expected.extend_from_slice(b"IHDR");
        expected.extend_from_slice(&header);
        expected.extend_from_slice(&crc32(&[b"IHDR", &header]).to_be_bytes());
        let mut zlib = vec![0x78, 0x01, 0x01, 4, 0, !4u8, 0xFF];
        zlib.extend_from_slice(&raw);
        zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
        expected.extend_from_slice(&(zlib.len() as u32).to_be_bytes());
        expected.extend_from_slice(b"IDAT");
        expected.extend_from_slice(&zlib);
        expected.extend_from_slice(&crc32(&[b"IDAT", &zlib]).to_be_bytes());
        expected.extend_from_slice(&[0, 0, 0, 0]);
        expected.extend_from_slice(b"IEND");
        expected.extend_from_slice(&0xAE42_6082u32.to_be_bytes());
        assert_eq!(png, expected);
    }

    /// Pixels come back exactly, whatever the block and chunk sizes, including blocks and chunks of one byte and an
    /// image larger than one stored block.
    #[test]
    fn pixels_survive_every_block_and_chunk_boundary() {
        for (width, height) in [(1, 1), (3, 2), (7, 5), (200, 120)] {
            let rgb = sample(width, height);
            for (block, chunk) in [
                (1, 1),
                (2, 3),
                (7, 13),
                (4096, 777),
                (MAX_STORED_BLOCK, IDAT_CHUNK),
            ] {
                let png = encode_rgb(width, height, &rgb, block, chunk).unwrap();
                let decoded = decode(&png).unwrap();
                assert_eq!((decoded.width, decoded.height), (width, height));
                assert_eq!(
                    decoded.rgb, rgb,
                    "{width}x{height} block {block} chunk {chunk}"
                );
            }
        }
        // 200x120 RGB with filter bytes is 72 120 bytes: two stored blocks at the default size.
        let png = encode_rgb(200, 120, &sample(200, 120), MAX_STORED_BLOCK, IDAT_CHUNK).unwrap();
        assert_eq!(png.len(), 8 + 25 + (12 + 2 + 2 * 5 + 72_120 + 4) + 12);
    }

    #[test]
    fn invalid_input_is_refused() {
        assert!(encode_rgb(0, 1, &[], MAX_STORED_BLOCK, IDAT_CHUNK).is_err());
        assert!(encode_rgb(2, 1, &[0; 5], MAX_STORED_BLOCK, IDAT_CHUNK).is_err());
        assert!(encode_rgb(1, 1, &[0; 3], 0, IDAT_CHUNK).is_err());
        assert!(encode_rgb(1, 1, &[0; 3], 65_536, IDAT_CHUNK).is_err());
        assert!(encode_rgb(1, 1, &[0; 3], 1, 0).is_err());
        assert!(encode_rgb(70_000, 1, &[], MAX_STORED_BLOCK, IDAT_CHUNK).is_err());
    }

    /// Every single-byte change to a valid PNG is refused or decodes to the same pixels (bytes the format ignores do not
    /// exist here, so it is always refused); truncation and trailing bytes are refused.
    #[test]
    fn damaged_files_are_refused() {
        let rgb = sample(4, 3);
        let png = encode_rgb(4, 3, &rgb, 9, 11).unwrap();
        for i in 0..png.len() {
            let mut damaged = png.clone();
            damaged[i] ^= 0x10;
            assert!(decode(&damaged).is_err(), "byte {i}");
        }
        for cut in [0, 7, 8, 20, png.len() - 1] {
            assert!(decode(&png[..cut]).is_err(), "cut at {cut}");
        }
        let mut longer = png.clone();
        longer.push(0);
        assert!(decode(&longer).is_err());
    }

    #[test]
    fn canvases_encode_to_their_pixels() {
        let mut canvas = Canvas::new(5, 4, WHITE).unwrap();
        canvas.set(2, 3, Rgb(1, 2, 3));
        let decoded = decode(&encode(&canvas).unwrap()).unwrap();
        assert_eq!(decoded.rgb, canvas.pixels());
    }
}
