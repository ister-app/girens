//! The picture a server describes in a few letters (a BlurHash): the
//! colours of a cover, out of focus, to show while the cover is on its way.

use gtk::{gdk, glib};

const LETTERS: &[u8] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz#$%*+,-.:;=?@[]^_{|}~";

/// The number `text` is, in the 83 letters of a hash.
fn number(text: &[u8]) -> Option<u32> {
    text.iter().try_fold(0u32, |sum, letter| {
        let digit = LETTERS.iter().position(|known| known == letter)?;
        Some(sum * 83 + digit as u32)
    })
}

fn to_linear(value: u32) -> f32 {
    let value = value as f32 / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(value: f32) -> u8 {
    let value = value.clamp(0.0, 1.0);
    let value = if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    };
    (value * 255.0 + 0.5) as u8
}

/// The pixels of `hash`, `width` by `height`, as red, green and blue.
/// `None` for what is not a hash.
pub fn pixels(hash: &str, width: usize, height: usize) -> Option<Vec<u8>> {
    let hash = hash.as_bytes();
    if hash.len() < 6 {
        return None;
    }
    let size = number(&hash[..1])?;
    let (across, down) = ((size % 9 + 1) as usize, (size / 9 + 1) as usize);
    if hash.len() != 4 + 2 * across * down {
        return None;
    }
    let most = (number(&hash[1..2])? + 1) as f32 / 166.0;
    let mut colours = Vec::with_capacity(across * down);
    let first = number(&hash[2..6])?;
    colours.push([
        to_linear(first >> 16),
        to_linear((first >> 8) & 255),
        to_linear(first & 255),
    ]);
    for part in hash[6..].chunks(2) {
        let value = number(part)?;
        let part = |value: u32| {
            let value = (value as f32 - 9.0) / 9.0;
            value.abs().powi(2).copysign(value) * most
        };
        colours.push([part(value / 361), part(value / 19 % 19), part(value % 19)]);
    }
    let mut pixels = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            let mut colour = [0f32; 3];
            for (index, part) in colours.iter().enumerate() {
                let (i, j) = (index % across, index / across);
                let weight = (std::f32::consts::PI * x as f32 * i as f32 / width as f32).cos()
                    * (std::f32::consts::PI * y as f32 * j as f32 / height as f32).cos();
                for (sum, value) in colour.iter_mut().zip(part) {
                    *sum += value * weight;
                }
            }
            pixels.extend(colour.map(to_srgb));
        }
    }
    Some(pixels)
}

/// `hash` as a small picture, which is stretched over the place of the
/// real one.
pub fn texture(hash: &str) -> Option<gdk::Texture> {
    const SIDE: usize = 24;
    let pixels = pixels(hash, SIDE, SIDE)?;
    Some(
        gdk::MemoryTexture::new(
            SIDE as i32,
            SIDE as i32,
            gdk::MemoryFormat::R8g8b8,
            &glib::Bytes::from_owned(pixels),
            SIDE * 3,
        )
        .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hash_of_one_colour_is_that_colour_everywhere() {
        // One part: the size is 0, then the strength, then the colour
        // 0x336699 in four letters.
        let colour = 0x33_66_99u32;
        let mut letters = Vec::new();
        let mut rest = colour;
        for _ in 0..4 {
            letters.push(LETTERS[(rest % 83) as usize]);
            rest /= 83;
        }
        letters.reverse();
        let hash = format!("00{}", String::from_utf8(letters).unwrap());
        let pixels = pixels(&hash, 2, 2).unwrap();
        assert_eq!(pixels, [0x33, 0x66, 0x99].repeat(4));
    }

    #[test]
    fn what_is_not_a_hash_gives_nothing() {
        assert!(pixels("", 4, 4).is_none());
        assert!(pixels("LEHV6nWB2yk8", 4, 4).is_none());
        assert!(pixels("00 éé", 4, 4).is_none());
    }

    #[test]
    fn a_real_hash_has_a_pixel_for_every_place() {
        let pixels = pixels("LEHV6nWB2yk8pyo0adR*.7kCMdnj", 8, 6).unwrap();
        assert_eq!(pixels.len(), 8 * 6 * 3);
    }
}
