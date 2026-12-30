//! Messages of the Tuya protocol in the local network, versions 3.3 to 3.5.
//! There is no official description; the layout is the one that tinytuya and
//! others found out.

use aws_lc_rs::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::cipher::{
    AES_128, DecryptionContext, EncryptingKey, PaddedBlockDecryptingKey, PaddedBlockEncryptingKey,
    UnboundCipherKey,
};
use hmac::{Hmac, Mac};
use remoteanything_protocol::handshake::same;
use sha2::Sha256;

pub type Key = [u8; 16];

/// Known to everybody: MD5 of a constant in the firmware. Devices announce
/// themselves with it.
pub const ANNOUNCE_KEY: Key =
    [0x6c, 0x1e, 0xc8, 0xe2, 0xbb, 0x9b, 0xb5, 0x9a, 0xb5, 0x0b, 0x0d, 0xaf, 0x64, 0x9b, 0x41, 0x0a];

pub const NEGOTIATE: u32 = 3;
pub const NEGOTIATED: u32 = 4;
pub const NEGOTIATION_DONE: u32 = 5;
pub const CONTROL: u32 = 7;
pub const STATUS: u32 = 8;
pub const QUERY: u32 = 10;
pub const CONTROL_NEW: u32 = 13;
pub const QUERY_NEW: u32 = 16;

const OLD: [u8; 4] = [0, 0, 0x55, 0xaa];
const OLD_END: [u8; 4] = [0, 0, 0xaa, 0x55];
const NEW: [u8; 4] = [0, 0, 0x66, 0x99];
const NEW_END: [u8; 4] = [0, 0, 0x99, 0x66];
/// 16 bytes that the light thought up, and the proof that it has the key.
const NEGOTIATED_LENGTH: usize = 16 + 32;
/// Lights say little. Anything longer is not one, or is out of step.
const MAX: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    V33,
    V34,
    V35,
}

impl Version {
    pub const ALL: [Version; 3] = [Version::V35, Version::V34, Version::V33];

    pub fn name(self) -> &'static str {
        match self {
            Version::V33 => "3.3",
            Version::V34 => "3.4",
            Version::V35 => "3.5",
        }
    }

    pub fn parse(text: &str) -> Option<Version> {
        Version::ALL.into_iter().find(|v| v.name() == text)
    }

    /// Stands before the content of most messages.
    fn head(self) -> [u8; 15] {
        let mut head = [0; 15];
        head[..3].copy_from_slice(self.name().as_bytes());
        head
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub command: u32,
    /// Not zero when the device refuses.
    pub code: u32,
    pub content: Vec<u8>,
}

/// It is not a message, or the key does not open it.
#[derive(Debug, PartialEq, Eq)]
pub struct Unreadable;

fn has_head(command: u32) -> bool {
    matches!(command, CONTROL | CONTROL_NEW | STATUS)
}

pub fn write(version: Version, key: &Key, number: u32, command: u32, content: &[u8]) -> Vec<u8> {
    let mut text = Vec::new();
    if version != Version::V33 && has_head(command) {
        text.extend(version.head());
    }
    text.extend(content);
    if version == Version::V35 {
        return seal(key, crate::files::random(), number, command, text);
    }
    let mut body = lock(key, text);
    if version == Version::V33 && has_head(command) {
        body.splice(..0, version.head());
    }
    let end = if version == Version::V33 { 4 } else { 32 } + OLD_END.len();
    let mut all = [&OLD[..], &number.to_be_bytes(), &command.to_be_bytes()].concat();
    all.extend(((body.len() + end) as u32).to_be_bytes());
    all.extend(body);
    if version == Version::V33 {
        all.extend(crc32(&all).to_be_bytes());
    } else {
        all.extend(sign(key, &all));
    }
    all.extend(OLD_END);
    all
}

/// Takes the first message off `bytes`, or nothing until all of it is there.
pub fn read(version: Version, key: &Key, bytes: &mut Vec<u8>) -> Result<Option<Frame>, Unreadable> {
    let new = version == Version::V35;
    let (start, head, end) = if new { (NEW, 18, 4) } else { (OLD, 16, 0) };
    if bytes.len() < head {
        return Ok(None);
    }
    let number = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    let (command, length) = (number(head - 8), number(head - 4) as usize);
    if bytes[..4] != start || length > MAX {
        return Err(Unreadable);
    }
    if bytes.len() < head + length + end {
        return Ok(None);
    }
    let all: Vec<u8> = bytes.drain(..head + length + end).collect();
    let (code, mut content) = if new {
        let mut text = open(key, &all[4..head], &all[head..head + length])?;
        // Only an answer begins with a code, and it is a small number. What the two
        // sides think up for a new key can begin with anything, but its length is known.
        let coded = match command {
            NEGOTIATE | NEGOTIATION_DONE => false,
            NEGOTIATED => text.len() >= 4 + NEGOTIATED_LENGTH,
            _ => text.first() == Some(&0) && text.len() >= 4,
        };
        let code = if coded { take_code(&mut text) } else { 0 };
        (code, text)
    } else {
        let check = if version == Version::V33 { 4 } else { 32 } + OLD_END.len();
        let signed = all.len().checked_sub(check).filter(|at| *at >= head).ok_or(Unreadable)?;
        let given = &all[signed..all.len() - OLD_END.len()];
        let good = if version == Version::V33 {
            given == crc32(&all[..signed]).to_be_bytes()
        } else {
            given.try_into().is_ok_and(|given| same(given, &sign(key, &all[..signed])))
        };
        if !good {
            return Err(Unreadable);
        }
        let mut body = all[head..signed].to_vec();
        // Blocks have 16 bytes and the open head 15, so this tells whether there is a code.
        let code = if matches!(body.len() % 16, 3 | 4) { take_code(&mut body) } else { 0 };
        if version == Version::V33 && body.starts_with(b"3.3") {
            body.drain(..15.min(body.len()));
        }
        (code, if body.is_empty() { body } else { unlock(key, body)? })
    };
    if content.starts_with(&version.head()) {
        content.drain(..15);
    }
    Ok(Some(Frame { command, code, content }))
}

fn take_code(bytes: &mut Vec<u8>) -> u32 {
    let code: Vec<u8> = bytes.drain(..4).collect();
    u32::from_be_bytes(code.try_into().unwrap())
}

/// What a device says about itself to everybody in the network.
pub fn announcement(packet: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = packet.to_vec();
    let text = if packet.starts_with(&NEW) {
        read(Version::V35, &ANNOUNCE_KEY, &mut bytes).ok()??.content
    } else {
        read(Version::V33, &ANNOUNCE_KEY, &mut bytes).ok()??.content
    };
    let end = text.iter().rposition(|b| *b != 0)?;
    Some(text[..=end].to_vec())
}

/// The key of one connection, made from what both sides thought up.
pub fn session_key(version: Version, key: &Key, ours: &Key, theirs: &Key) -> Key {
    let mut mixed: Key = std::array::from_fn(|i| ours[i] ^ theirs[i]);
    if version == Version::V35 {
        let nonce = Nonce::assume_unique_for_key(ours[..12].try_into().unwrap());
        // Only the text is the key, nobody sends the tag.
        let _ =
            gcm(key).seal_in_place_separate_tag(nonce, Aad::empty(), &mut mixed).expect("a short text fits");
    } else {
        let cipher = UnboundCipherKey::new(&AES_128, key).expect("the key has the right length");
        let cipher = EncryptingKey::ecb(cipher).expect("the key is good for this");
        cipher.encrypt(&mut mixed).expect("it is one block");
    }
    mixed
}

pub fn sign(key: &Key, text: &[u8]) -> [u8; 32] {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("any length is good");
    mac.update(text);
    mac.finalize().into_bytes().into()
}

fn lock(key: &Key, mut text: Vec<u8>) -> Vec<u8> {
    let cipher = UnboundCipherKey::new(&AES_128, key).expect("the key has the right length");
    let cipher = PaddedBlockEncryptingKey::ecb_pkcs7(cipher).expect("the key is good for this");
    cipher.encrypt(&mut text).expect("a short text fits");
    text
}

fn unlock(key: &Key, mut body: Vec<u8>) -> Result<Vec<u8>, Unreadable> {
    let cipher = UnboundCipherKey::new(&AES_128, key).expect("the key has the right length");
    let cipher = PaddedBlockDecryptingKey::ecb_pkcs7(cipher).expect("the key is good for this");
    let text = cipher.decrypt(&mut body, DecryptionContext::None).map_err(|_| Unreadable)?;
    Ok(text.to_vec())
}

fn gcm(key: &Key) -> LessSafeKey {
    LessSafeKey::new(UnboundKey::new(&AES_128_GCM, key).expect("the key has the right length"))
}

fn seal(key: &Key, nonce: [u8; 12], number: u32, command: u32, mut text: Vec<u8>) -> Vec<u8> {
    let length = (nonce.len() + text.len() + 16) as u32;
    let head = [&[0, 0][..], &number.to_be_bytes(), &command.to_be_bytes(), &length.to_be_bytes()].concat();
    gcm(key)
        .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(&head), &mut text)
        .expect("a short text fits");
    [&NEW[..], &head, &nonce, &text, &NEW_END].concat()
}

fn open(key: &Key, head: &[u8], body: &[u8]) -> Result<Vec<u8>, Unreadable> {
    let (nonce, text) = body.split_first_chunk::<12>().ok_or(Unreadable)?;
    let mut text = text.to_vec();
    let nonce = Nonce::assume_unique_for_key(*nonce);
    let open = gcm(key).open_in_place(nonce, Aad::from(head), &mut text).map_err(|_| Unreadable)?;
    Ok(open.to_vec())
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |c, _| (c >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(c & 1)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Key = *b"0123456789abcdef";
    const STATE: &[u8] = br#"{"dps":{"20":true,"22":500}}"#;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
    }

    // All of these were made by tinytuya 1.22.1.
    const ANSWER_33: &str = "000055aa000000010000000a0000002c000000006c43740537c46421392c83bfa222a5ee23a505a5f798f0d93e34296ee6a53506282487cf0000aa55";
    const PUSH_33: &str = "000055aa00000000000000080000003b00000000332e330000000000000000000000006c43740537c46421392c83bfa222a5ee23a505a5f798f0d93e34296ee6a535068d526b480000aa55";
    const CONTROL_33: &str = "000055aa000000070000000700000037332e330000000000000000000000006c43740537c46421392c83bfa222a5ee23a505a5f798f0d93e34296ee6a535065f48cce30000aa55";
    const PUSH_34: &str = "000055aa000000000000000800000058000000004490b05d74be9368c24a038cbaeded8e7dafb7b4370dab264878a7dbed692891bc29139d63e9fc37c651356956655b9b8e0d62465cffd9664b6581ca710a8f87d7f8ad4f7e807b582a062e66d4721ae30000aa55";
    const CONTROL_34: &str = "000055aa000000070000000d000000544490b05d74be9368c24a038cbaeded8e7dafb7b4370dab264878a7dbed692891bc29139d63e9fc37c651356956655b9b1ea2a1fdf81a6506f974523c705221a9f4175fa32c1577deea133028310fd1520000aa55";
    const PUSH_35: &str = "00006699000000000009000000080000004b6162636465666768696a6b6ce5d27cb5608b6ca55930b43af63edf090a15ec9c1a9f4321a6c6b65a60676a8b686c2af41291e37aa7cf3d6f1fab77deb630a748d18a570584c6d35360e52900009966";
    const CONTROL_35: &str = "000066990000000000070000000d000000476162636465666768696a6b6cd6fc49b553a559a55930b43af63edf7228719c941ac14870b6ccef4226253dd4303c6da31c89e478b588750b793c676890039682cbc8bf8615c04100009966";
    const ANNOUNCED_33: &str = "000055aa00000000000000130000005c0000000046aa8a35a8c9739c5ff8eb5592f4a278738e43b9793befcd5f19ea93d29276f3c4d1dd7465fa6800da3455be5c6271f0c9259d5a77563a6163994d7bd775e0966eda8eea40e93b1e3fc14a2570e18279eebb2d770000aa55";
    const ANNOUNCED_35: &str = "00006699000000000000000000130000006b6162636465666768696a6b6c1cd011bd3b17d6f42719ae86081073f14acefae19c151e39de4c2a705d43be516c75cd7afa49cffdcb56a131682307b3bb1949e7bed6be4384179fefa27da69221759b784c15bceef1319921b064501d39aa9ac83fe4707717f4142898f35800009966";

    #[test]
    fn what_others_wrote_is_read() {
        for (version, command, text) in [
            (Version::V33, QUERY, ANSWER_33),
            (Version::V33, STATUS, PUSH_33),
            (Version::V34, STATUS, PUSH_34),
            (Version::V35, STATUS, PUSH_35),
        ] {
            let whole = hex(text);
            for cut in 0..whole.len() {
                assert_eq!(read(version, &KEY, &mut whole[..cut].to_vec()), Ok(None), "{version:?} {cut}");
            }
            let mut two = [&whole[..], &whole[..9]].concat();
            let frame = read(version, &KEY, &mut two).unwrap().unwrap();
            assert_eq!(frame, Frame { command, code: 0, content: STATE.to_vec() }, "{version:?}");
            assert_eq!(two, whole[..9]);
            assert!(read(version, b"0123456789abcdeF", &mut whole.clone()).is_err(), "{version:?}");
            for at in [0, 30, whole.len() - 5] {
                let mut broken = whole.clone();
                broken[at] ^= 1;
                assert!(read(version, &KEY, &mut broken).is_err(), "{version:?} {at}");
            }
        }
    }

    #[test]
    fn others_would_write_the_same() {
        assert_eq!(write(Version::V33, &KEY, 7, CONTROL, STATE), hex(CONTROL_33));
        assert_eq!(write(Version::V34, &KEY, 7, CONTROL_NEW, STATE), hex(CONTROL_34));
        let text = [&Version::V35.head()[..], STATE].concat();
        assert_eq!(seal(&KEY, *b"abcdefghijkl", 7, CONTROL_NEW, text), hex(CONTROL_35));
    }

    #[test]
    fn announcements() {
        for (version, text) in [("3.3", ANNOUNCED_33), ("3.5", ANNOUNCED_35)] {
            let said: serde_json::Value = serde_json::from_slice(&announcement(&hex(text)).unwrap()).unwrap();
            assert_eq!(said["version"], version);
            assert_eq!(said["gwId"], "bf00000000000000test");
        }
        assert_eq!(announcement(b"anything else"), None);
        assert_eq!(announcement(&[]), None);
    }

    #[test]
    fn a_negotiation_may_begin_with_a_zero() {
        let content = [0; NEGOTIATED_LENGTH];
        for version in Version::ALL {
            for (command, length) in
                [(NEGOTIATE, 16), (NEGOTIATED, NEGOTIATED_LENGTH), (NEGOTIATION_DONE, 32)]
            {
                let mut bytes = write(version, &KEY, 1, command, &content[..length]);
                let frame = read(version, &KEY, &mut bytes).unwrap().unwrap();
                assert_eq!(
                    frame,
                    Frame { command, code: 0, content: content[..length].to_vec() },
                    "{version:?}"
                );
            }
        }
        // Some lights put a code before it, and before other answers.
        for (command, code, rest) in
            [(NEGOTIATED, 0, &content[..]), (CONTROL_NEW, 1, b""), (QUERY_NEW, 0, STATE)]
        {
            let text = [&u32::to_be_bytes(code)[..], rest].concat();
            let frame =
                read(Version::V35, &KEY, &mut seal(&KEY, [1; 12], 1, command, text)).unwrap().unwrap();
            assert_eq!(frame, Frame { command, code, content: rest.to_vec() });
        }
    }

    #[test]
    fn a_length_from_nowhere_is_refused() {
        for version in Version::ALL {
            let start = if version == Version::V35 { NEW } else { OLD };
            for length in [0, 1, 7, 11, 27, u32::MAX] {
                let mut bytes = [&start[..], &[0; 14]].concat();
                let at = if version == Version::V35 { 14 } else { 12 };
                bytes[at..at + 4].copy_from_slice(&length.to_be_bytes());
                bytes.extend([0; 64]);
                assert_eq!(read(version, &KEY, &mut bytes), Err(Unreadable), "{version:?} {length}");
            }
        }
    }
}
