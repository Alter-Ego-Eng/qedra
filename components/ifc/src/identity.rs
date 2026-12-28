//! New GlobalIds, by a rule: the same file and the same edit give the same.

/// The digits of a GlobalId, in their order.
const DIGITS: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// Whether `text` is written as a GlobalId: 128 bits in 22 digits.
pub fn is_global_id(text: &str) -> bool {
    text.len() == 22 && text.as_bytes()[0] < b'4' && text.bytes().all(|b| DIGITS.contains(&b))
}

/// The GlobalId made from `parts`, which say what it is for: the first 128
/// bits of their SHA-256, with the version and variant of a UUID made by a
/// rule of one's own (RFC 9562, version 8).
pub fn global_id(parts: &[&str]) -> String {
    let mut text = Vec::new();
    for p in parts {
        // The length first: no two lists of parts are one text.
        text.extend_from_slice(&(p.len() as u64).to_be_bytes());
        text.extend_from_slice(p.as_bytes());
    }
    let digest = sha256(&text);
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = bytes[6] & 0x0f | 0x80;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let mut n = u128::from_be_bytes(bytes);
    let mut out = [0u8; 22];
    for d in out.iter_mut().rev() {
        *d = DIGITS[(n & 63) as usize];
        n >>= 6;
    }
    out.iter().map(|b| char::from(*b)).collect()
}

/// The first 32 bits of the fractional parts of the cube roots of the first
/// 64 primes, and of the square roots of the first 8 (FIPS 180-4): computed,
/// rather than a table to copy.
fn constants() -> ([u32; 64], [u32; 8]) {
    let primes = (2u128..).filter(|n| (2..*n).take_while(|d| d * d <= *n).all(|d| n % d != 0));
    let (mut k, mut h) = ([0; 64], [0; 8]);
    for (i, p) in primes.take(64).enumerate() {
        k[i] = root(p << 96, 3) as u32;
        if i < 8 {
            h[i] = root(p << 64, 2) as u32;
        }
    }
    (k, h)
}

/// The whole part of a root of `n`, found bit by bit.
fn root(n: u128, power: u32) -> u128 {
    (0..42).rev().fold(0u128, |r, bit| {
        let next = r | 1 << bit;
        match next.checked_pow(power) {
            Some(x) if x <= n => next,
            _ => r,
        }
    })
}

/// SHA-256 (FIPS 180-4): a few lines rather than a dependency.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let (k, mut h) = constants();
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in message.chunks(64) {
        let mut w = [0u32; 64];
        for (i, b) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let (a, b) = (w[i - 15], w[i - 2]);
            let s0 = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
            let s1 = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let choice = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(choice)
                .wrapping_add(k[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let most = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(most);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for (x, y) in h.iter_mut().zip(v) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0; 32];
    for (o, x) in out.chunks_mut(4).zip(h) {
        o.copy_from_slice(&x.to_be_bytes());
    }
    out
}

/// A digest in hexadecimal.
pub fn hex(digest: &[u8; 32]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digests_of_the_standard() {
        for (text, digest) in [
            (
                "",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                "abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
        ] {
            assert_eq!(hex(&sha256(text.as_bytes())), digest);
        }
    }

    #[test]
    fn a_global_id_is_made_by_a_rule() {
        let one = global_id(&["type", "2O2Fr$t4X7Zf8NOew3FNbT"]);
        assert!(is_global_id(&one), "{one}");
        assert_eq!(one, global_id(&["type", "2O2Fr$t4X7Zf8NOew3FNbT"]));
        assert_ne!(one, global_id(&["type2", "O2Fr$t4X7Zf8NOew3FNbT"]));
        assert!(!is_global_id("4O2Fr$t4X7Zf8NOew3FNbT") && !is_global_id("2O2F"));
    }
}
