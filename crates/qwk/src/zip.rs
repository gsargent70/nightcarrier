//! Just enough of ZIP for mail packets: every member read from the
//! central directory (stored or deflated, checked against its CRC), and
//! a new archive written with deflated members.

use std::io::{Read, Write};

/// The most a packet may unpack to, all members together.
pub const MAX_UNPACKED: usize = 256 * 1024 * 1024;
/// The most members read from one archive.
pub const MAX_MEMBERS: usize = 4096;

/// One file of an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// Its name, without any folders.
    pub name: String,
    pub data: Vec<u8>,
}

/// The packers boards offered besides ZIP, by how their files begin.
fn other_packer(data: &[u8]) -> Option<&'static str> {
    let at = |i: usize, s: &[u8]| data.get(i..i + s.len()) == Some(s);
    if at(0, b"\x60\xEA") {
        Some("ARJ")
    } else if at(2, b"-lh") || at(2, b"-lz") {
        Some("LHA")
    } else if at(0, b"Rar!") {
        Some("RAR")
    } else if at(0, b"7z\xBC\xAF") {
        Some("7-Zip")
    } else if at(0, b"ZOO ") {
        Some("ZOO")
    } else if at(0, b"\x1F\x8B") {
        Some("gzip")
    } else if at(0, b"\x1A") && data.get(1).is_some_and(|&m| (1..=9).contains(&m)) {
        Some("ARC")
    } else {
        None
    }
}

/// The files in a ZIP archive, in the order of its directory.
pub fn read(data: &[u8]) -> Result<Vec<Member>, String> {
    let bad = || match other_packer(data) {
        Some(packer) => format!(
            "this packet is packed with {packer}, which NightCarrier can't unpack: \
             choose ZIP in the board's mail settings"
        ),
        None => "this isn't a ZIP file".to_string(),
    };
    let bytes = |at: usize, len: usize| -> Result<&[u8], String> {
        at.checked_add(len)
            .and_then(|end| data.get(at..end))
            .ok_or_else(bad)
    };
    let u16_at = |at: usize| -> Result<usize, String> {
        let b = bytes(at, 2)?;
        Ok(usize::from(u16::from_le_bytes([b[0], b[1]])))
    };
    let u32_at = |at: usize| -> Result<u32, String> {
        let b = bytes(at, 4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    // The end record: the last "PK\5\6" (a comment may follow it).
    let eocd = (0..data.len().saturating_sub(21))
        .rev()
        .take(65_536 + 22)
        .find(|&i| data[i..].starts_with(b"PK\x05\x06"))
        .ok_or_else(bad)?;
    let count = u16_at(eocd + 10)?;
    let mut at = u32_at(eocd + 16)? as usize;
    if count > MAX_MEMBERS {
        return Err(format!("this ZIP holds too many files ({count})"));
    }
    let mut members = Vec::new();
    let mut total = 0usize;
    for _ in 0..count {
        if u32_at(at)? != 0x0201_4B50 {
            return Err(bad());
        }
        let flags = u16_at(at + 8)?;
        let method = u16_at(at + 10)?;
        let crc = u32_at(at + 16)?;
        let packed = u32_at(at + 20)?;
        let size = u32_at(at + 24)?;
        let (name_len, extra_len, comment_len) =
            (u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?);
        let local = u32_at(at + 42)?;
        let path = String::from_utf8_lossy(bytes(at + 46, name_len)?).into_owned();
        at += 46 + name_len + extra_len + comment_len;
        if path.ends_with('/') || path.ends_with('\\') {
            continue;
        }
        let name = path.rsplit(['/', '\\']).next().unwrap_or("").to_string();
        if flags & 1 != 0 {
            return Err(format!("{name} is locked with a password"));
        }
        if packed == u32::MAX || size == u32::MAX || local == u32::MAX {
            return Err(format!("{name} is too big"));
        }
        let (packed, size, local) = (packed as usize, size as usize, local as usize);
        total = total.saturating_add(size);
        if total > MAX_UNPACKED {
            return Err("this ZIP unpacks to more than NightCarrier will read".into());
        }
        if u32_at(local)? != 0x0403_4B50 {
            return Err(bad());
        }
        let start = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
        let raw = bytes(start, packed)?;
        let body = match method {
            0 => raw.to_vec(),
            8 => {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(raw)
                    .take(size as u64 + 1)
                    .read_to_end(&mut out)
                    .map_err(|_| format!("{name} can't be unpacked"))?;
                out
            }
            m => {
                return Err(format!(
                    "{name} is packed a way NightCarrier can't read (ZIP method {m})"
                ));
            }
        };
        let mut sum = flate2::Crc::new();
        sum.update(&body);
        if body.len() != size || sum.sum() != crc {
            return Err(format!("{name} fails its checksum"));
        }
        members.push(Member { name, data: body });
    }
    Ok(members)
}

/// A date and time as MS-DOS keeps them in a ZIP.
fn dos_time(when: crate::Stamp) -> (u16, u16) {
    let year = when.year.clamp(1980, 2107) - 1980;
    (
        (when.hour << 11 | when.minute << 5) as u16,
        (year << 9 | when.month.clamp(1, 12) << 5 | when.day.clamp(1, 31)) as u16,
    )
}

/// A ZIP archive of `members` (name and contents), each deflated, dated
/// `when`.
pub fn write(members: &[(&str, &[u8])], when: crate::Stamp) -> Vec<u8> {
    let (time, date) = dos_time(when);
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, data) in members {
        let mut crc = flate2::Crc::new();
        crc.update(data);
        let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(data).expect("writing to memory");
        let packed = e.finish().expect("writing to memory");
        // Version needed (2.0), flags, method (deflate), time, date, CRC,
        // sizes, name and extra lengths: the same in both headers.
        let mut common = Vec::new();
        common.extend_from_slice(&[20, 0, 0, 0, 8, 0]);
        common.extend_from_slice(&time.to_le_bytes());
        common.extend_from_slice(&date.to_le_bytes());
        common.extend_from_slice(&crc.sum().to_le_bytes());
        common.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        common.extend_from_slice(&(data.len() as u32).to_le_bytes());
        common.extend_from_slice(&(name.len() as u16).to_le_bytes());
        common.extend_from_slice(&[0, 0]);
        let offset = out.len() as u32;
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&common);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&packed);
        // Made by (2.0, MS-DOS), then as above, then: comment length, disk,
        // internal and external attributes, where the member starts.
        directory.extend_from_slice(b"PK\x01\x02\x14\x00");
        directory.extend_from_slice(&common);
        directory.extend_from_slice(&[0; 10]);
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(name.as_bytes());
    }
    let start = out.len() as u32;
    let count = (members.len() as u16).to_le_bytes();
    out.extend_from_slice(&directory);
    out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
    out.extend_from_slice(&count);
    out.extend_from_slice(&count);
    out.extend_from_slice(&(directory.len() as u32).to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHEN: crate::Stamp = crate::Stamp {
        year: 2026,
        month: 12,
        day: 26,
        hour: 21,
        minute: 5,
    };

    #[test]
    fn what_is_written_reads_back() {
        let big = vec![b'x'; 70_000];
        let z = write(
            &[("A.TXT", b"hello"), ("EMPTY", b""), ("BIG.DAT", &big)],
            WHEN,
        );
        let m = read(&z).unwrap();
        assert_eq!(m.len(), 3);
        assert_eq!(
            (m[0].name.as_str(), m[0].data.as_slice()),
            ("A.TXT", &b"hello"[..])
        );
        assert!(m[1].data.is_empty());
        assert_eq!(m[2].data, big);
        assert!(z.len() < 2000, "the repeated text packs small: {}", z.len());
    }

    #[test]
    fn damage_and_other_packers_are_refused_by_name() {
        let z = write(&[("A.TXT", b"hello hello hello hello")], WHEN);
        // One changed byte of the packed text: the checksum catches it, or
        // the unpacking does.
        let mut hurt = z.clone();
        hurt[36] ^= 0x55;
        let why = read(&hurt).unwrap_err();
        assert!(why.contains("A.TXT"), "{why}");
        for cut in 0..z.len() {
            assert!(read(&z[..cut]).is_err(), "cut at {cut}");
        }
        assert_eq!(read(b"hello").unwrap_err(), "this isn't a ZIP file");
        let why = read(b"\x60\xEA rest of an ARJ file").unwrap_err();
        assert!(why.contains("ARJ") && why.contains("choose ZIP"), "{why}");
        assert!(read(b"\x21\x00-lh5-").unwrap_err().contains("LHA"));
        // A password.
        let mut locked = z.clone();
        let dir = locked.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        locked[dir + 8] |= 1;
        assert!(read(&locked).unwrap_err().contains("password"));
    }

    #[test]
    fn folders_are_dropped_from_names() {
        let z = write(&[("mail/VERT/CONTROL.DAT", b"x"), ("mail/", b"")], WHEN);
        let m = read(&z).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].name, "CONTROL.DAT");
    }
}
