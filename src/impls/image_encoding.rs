use libwebp_sys::{WebPConfig, WebPEncode, WebPMemoryWrite, WebPMemoryWriter, WebPMemoryWriterClear, WebPMemoryWriterInit, WebPPicture, WebPPictureFree, WebPPictureImportRGBA, WebPPreset};
use miniz_oxide::deflate::core::{compress, CompressorOxide, TDEFLFlush, TDEFLStatus};

const SRGB_PROFILE: &[u8] = include_bytes!("../../data/srgb.icc");
const PNG_CHUNK: usize = 4096;
const DEFLATE_BUFFER: usize = 32768;
const LARGEST_WEBP_SIDE: u32 = 16383;
const LARGEST_JPEG_SIDE: u32 = 65500;
const PROFILE_FLAG: u8 = 0x20;
const ALPHA_FLAG: u8 = 0x10;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
  Png,
  Jpeg,
  Webp,
}

impl Format {
  pub fn parse(kind: &str) -> Format {
    match kind.to_ascii_lowercase().as_str() {
      "image/jpeg" => Format::Jpeg,
      "image/webp" => Format::Webp,
      _ => Format::Png,
    }
  }

  pub fn mime(self) -> &'static str {
    match self {
      Format::Png => "image/png",
      Format::Jpeg => "image/jpeg",
      Format::Webp => "image/webp",
    }
  }
}

pub struct Raster<'a> {
  pub width: u32,
  pub height: u32,
  pub pixels: &'a [u8],
  pub has_profile: bool,
}

pub fn encode(raster: &Raster, format: Format, quality: Option<f64>) -> Option<Vec<u8>> {
  match format {
    Format::Png => Some(png(raster)),
    Format::Jpeg => jpeg(raster, quality.unwrap_or(0.92)),
    Format::Webp => webp(raster, quality.unwrap_or(0.8)),
  }
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
  out.extend_from_slice(&(body.len() as u32).to_be_bytes());
  let start = out.len();
  out.extend_from_slice(kind);
  out.extend_from_slice(body);
  let checksum = super::canvas::crc32(&out[start..]);
  out.extend_from_slice(&checksum.to_be_bytes());
}

fn png(raster: &Raster) -> Vec<u8> {
  let stride = raster.width as usize * 4;
  let mut rows = Vec::with_capacity((stride + 1) * raster.height as usize);
  let mut previous = vec![0u8; stride];
  for row in raster.pixels.chunks_exact(stride) {
    rows.push(2);
    rows.extend(row.iter().zip(&previous).map(|(value, above)| value.wrapping_sub(*above)));
    previous.copy_from_slice(row);
  }
  let mut compressor = CompressorOxide::default();
  compressor.set_format_and_level(miniz_oxide::DataFormat::Zlib, 1);
  let mut deflate = |input: &[u8], flush: TDEFLFlush| {
    let mut out = Vec::new();
    let mut buffer = [0u8; DEFLATE_BUFFER];
    let mut consumed = 0;
    loop {
      let (status, read, written) = compress(&mut compressor, &input[consumed..], &mut buffer, flush);
      consumed += read;
      out.extend_from_slice(&buffer[..written]);
      if status != TDEFLStatus::Okay || (written < buffer.len() && consumed >= input.len()) {
        return out;
      }
    }
  };
  let body = deflate(&rows, TDEFLFlush::Full);
  let end = deflate(&[], TDEFLFlush::Finish);
  let mut header = Vec::with_capacity(13);
  header.extend_from_slice(&raster.width.to_be_bytes());
  header.extend_from_slice(&raster.height.to_be_bytes());
  header.extend_from_slice(&[8, 6, 0, 0, 0]);
  let mut out = vec![137, 80, 78, 71, 13, 10, 26, 10];
  png_chunk(&mut out, b"IHDR", &header);
  for part in body.chunks(PNG_CHUNK) {
    png_chunk(&mut out, b"IDAT", part);
  }
  png_chunk(&mut out, b"IDAT", &end);
  png_chunk(&mut out, b"IEND", &[]);
  out
}

fn jpeg(raster: &Raster, quality: f64) -> Option<Vec<u8>> {
  if raster.width > LARGEST_JPEG_SIDE || raster.height > LARGEST_JPEG_SIDE {
    return None;
  }
  let quality = (quality * 100.0 + 0.5) as i32;
  let on_black: Vec<u8> = raster.pixels.chunks_exact(4).flat_map(|pixel| [premultiplied(pixel[0], pixel[3]), premultiplied(pixel[1], pixel[3]), premultiplied(pixel[2], pixel[3]), 255]).collect();
  let mut compressor = turbojpeg::Compressor::new().ok()?;
  compressor.set_quality(quality.clamp(1, 100)).ok()?;
  compressor.set_subsamp(if quality == 100 { turbojpeg::Subsamp::None } else { turbojpeg::Subsamp::Sub2x2 }).ok()?;
  compressor.set_optimize(true).ok()?;
  let image = turbojpeg::Image { pixels: &on_black[..], width: raster.width as usize, pitch: raster.width as usize * 4, height: raster.height as usize, format: turbojpeg::PixelFormat::RGBX };
  let mut out = compressor.compress_to_vec(image).ok()?;
  if raster.has_profile {
    let mut marker = vec![0xff, 0xe2];
    marker.extend_from_slice(&(SRGB_PROFILE.len() as u16 + 16).to_be_bytes());
    marker.extend_from_slice(b"ICC_PROFILE\0\x01\x01");
    marker.extend_from_slice(SRGB_PROFILE);
    let after_header = 4 + u16::from_be_bytes([out[4], out[5]]) as usize;
    out.splice(after_header..after_header, marker);
  }
  Some(out)
}

fn premultiplied(channel: u8, alpha: u8) -> u8 {
  let product = channel as u32 * alpha as u32 + 128;
  ((product + (product >> 8)) >> 8) as u8
}

pub fn stored_pixel(pixel: [u8; 4]) -> [u8; 4] {
  const UNIT: f32 = 1.0 / 255.0;
  let alpha = pixel[3];
  match alpha {
    0 => [0; 4],
    255 => pixel,
    _ => {
      let scale = 1.0 / (alpha as f32 * UNIT);
      let channel = |value: u8| ((premultiplied(value, alpha) as f32 * UNIT * scale).min(1.0) * 255.0).round_ties_even() as u8;
      [channel(pixel[0]), channel(pixel[1]), channel(pixel[2]), alpha]
    }
  }
}

fn webp(raster: &Raster, quality: f64) -> Option<Vec<u8>> {
  if raster.width > LARGEST_WEBP_SIDE || raster.height > LARGEST_WEBP_SIDE {
    return None;
  }
  let lossless = quality == 1.0;
  let mut config = WebPConfig::new_with_preset(WebPPreset::WEBP_PRESET_DEFAULT, if lossless { 75.0 } else { (quality * 100.0) as f32 }).ok()?;
  config.lossless = lossless as i32;
  config.method = if lossless { 0 } else { 3 };
  let mut picture = WebPPicture::new().ok()?;
  picture.use_argb = lossless as i32;
  picture.width = raster.width as i32;
  picture.height = raster.height as i32;
  let encoded = unsafe {
    let mut writer: WebPMemoryWriter = std::mem::zeroed();
    WebPMemoryWriterInit(&mut writer);
    let imported = WebPPictureImportRGBA(&mut picture, raster.pixels.as_ptr(), raster.width as i32 * 4) != 0;
    picture.writer = Some(WebPMemoryWrite);
    picture.custom_ptr = (&raw mut writer).cast();
    let encoded = (imported && WebPEncode(&config, &mut picture) != 0).then(|| std::slice::from_raw_parts(writer.mem, writer.size).to_vec());
    WebPPictureFree(&mut picture);
    WebPMemoryWriterClear(&mut writer);
    encoded
  }?;
  Some(if raster.has_profile { with_profile(raster, &encoded) } else { encoded })
}

fn riff_chunk(out: &mut Vec<u8>, kind: &[u8], body: &[u8]) {
  out.extend_from_slice(kind);
  out.extend_from_slice(&(body.len() as u32).to_le_bytes());
  out.extend_from_slice(body);
  if body.len() % 2 == 1 {
    out.push(0);
  }
}

fn with_profile(raster: &Raster, encoded: &[u8]) -> Vec<u8> {
  let mut image = Vec::new();
  let mut position = 12;
  while position + 8 <= encoded.len() {
    let length = u32::from_le_bytes([encoded[position + 4], encoded[position + 5], encoded[position + 6], encoded[position + 7]]) as usize;
    let kind = &encoded[position..position + 4];
    if kind != b"VP8X" {
      riff_chunk(&mut image, kind, &encoded[position + 8..position + 8 + length]);
    }
    position += 8 + length + length % 2;
  }
  let has_alpha = raster.pixels.chunks_exact(4).any(|pixel| pixel[3] != 255);
  let mut header = vec![PROFILE_FLAG | if has_alpha { ALPHA_FLAG } else { 0 }, 0, 0, 0];
  for side in [raster.width, raster.height] {
    header.extend_from_slice(&(side - 1).to_le_bytes()[..3]);
  }
  let mut body = b"WEBP".to_vec();
  riff_chunk(&mut body, b"VP8X", &header);
  riff_chunk(&mut body, b"ICCP", SRGB_PROFILE);
  body.extend_from_slice(&image);
  let mut out = b"RIFF".to_vec();
  out.extend_from_slice(&(body.len() as u32).to_le_bytes());
  out.extend_from_slice(&body);
  out
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn translucent_pixels_round_like_chrome() {
    assert_eq!(stored_pixel([12, 15, 18, 0]), [0, 0, 0, 0]);
    assert_eq!(stored_pixel([48, 51, 54, 1]), [0, 0, 0, 1]);
    assert_eq!(stored_pixel([160, 160, 160, 30]), [161, 161, 161, 30]);
    assert_eq!(stored_pixel([210, 210, 210, 36]), [213, 213, 213, 36]);
    assert_eq!(stored_pixel([1, 2, 3, 255]), [1, 2, 3, 255]);
  }

  #[test]
  fn every_format_has_its_own_signature() {
    let pixels = vec![200u8; 8 * 8 * 4];
    let raster = Raster { width: 8, height: 8, pixels: &pixels, has_profile: true };
    assert!(encode(&raster, Format::Png, None).unwrap().starts_with(b"\x89PNG"));
    assert!(encode(&raster, Format::Jpeg, None).unwrap().starts_with(&[0xff, 0xd8, 0xff, 0xe0]));
    let webp = encode(&raster, Format::Webp, None).unwrap();
    assert_eq!((&webp[..4], &webp[8..12]), (&b"RIFF"[..], &b"WEBP"[..]));
    assert_eq!(u32::from_le_bytes(webp[4..8].try_into().unwrap()) as usize + 8, webp.len());
  }
}
