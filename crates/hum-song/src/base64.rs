//! Bytes as text, in the standard alphabet with padding (RFC 4648).

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let bits = (0..3).fold(0u32, |bits, i| bits << 8 | u32::from(group.get(i).copied().unwrap_or(0)));
        for place in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * place)) as usize & 63];
            text.push(if place <= group.len() { letter as char } else { '=' });
        }
    }
    text
}

/// White space is skipped, and the padding may be missing.
pub fn decode(text: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut held) = (0u32, 0);
    let mut padded = false;
    for letter in text.bytes().filter(|b| !b.is_ascii_whitespace()) {
        if letter == b'=' {
            padded = true;
            continue;
        }
        let value = LETTERS.iter().position(|&l| l == letter);
        let Some(value) = value.filter(|_| !padded) else {
            return Err(format!("base64 text has an unexpected \"{}\"", letter.escape_ascii()));
        };
        bits = bits << 6 | value as u32;
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held) as u8);
        }
    }
    // What is left over is the filling of the last letter; a whole letter without a byte means that text is missing.
    if held >= 6 || bits & ((1 << held) - 1) != 0 {
        return Err("base64 text ends in the middle".to_owned());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::{decode, encode};

    #[test]
    fn the_examples_of_the_standard_come_out_right_both_ways() {
        let pairs = [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE=")];
        for (plain, text) in pairs {
            assert_eq!(encode(plain.as_bytes()), text);
            assert_eq!(decode(text).unwrap(), plain.as_bytes());
        }
        assert_eq!(encode(&[0xFB, 0xEF, 0xFF]), "++//");
    }

    #[test]
    fn every_byte_and_every_length_survives() {
        let bytes: Vec<u8> = (0..=255).chain((0..=255).rev()).collect();
        for length in 0..bytes.len() {
            assert_eq!(decode(&encode(&bytes[..length])).unwrap(), &bytes[..length]);
        }
    }

    #[test]
    fn damaged_text_is_refused_and_white_space_is_not_damage() {
        assert_eq!(decode("Zm 9v\nYg").unwrap(), b"foob");
        assert!(decode("Zm9-").is_err());
        assert!(decode("Zg==Zg==").is_err());
        assert!(decode("Zm9vY").is_err());
    }
}
