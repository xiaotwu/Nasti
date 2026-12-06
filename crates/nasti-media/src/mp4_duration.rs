//! YouTube's audio and video streams are fragmented MP4: the `moov` header already states the
//! whole length, and the fragments that follow state it again. AVFoundation adds the two, so a
//! 4:27 song reports 8:54 and the second half of the progress bar is silence the player cannot
//! leave. Zeroing the header's movie, track and media durations (same bytes, no other change)
//! makes AVFoundation count the fragments alone, which gives the real length.

/// How much of the start of a file is searched for the header.
pub(crate) const HEADER_LIMIT: usize = 256 * 1024;

/// What the first bytes of a file say about the duration fields to clear.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Header {
    /// The header is not complete in these bytes yet.
    NeedMore,
    /// Absolute byte ranges `(offset, length)` to zero; empty when nothing needs changing.
    Fields(Vec<(u64, u64)>),
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

/// Child boxes of `data[start..end]`: (type, box start, box end).
fn boxes(data: &[u8], start: usize, end: usize) -> Option<Vec<([u8; 4], usize, usize)>> {
    let mut found = Vec::new();
    let mut at = start;
    while at + 8 <= end {
        let size = match u32_at(data, at)? {
            1 => usize::try_from(u64_at(data, at + 8)?).ok()?,
            0 => end - at,
            size => size as usize,
        };
        if size < 8 || at + size > end {
            return None;
        }
        found.push((data.get(at + 4..at + 8)?.try_into().ok()?, at, at + size));
        at += size;
    }
    Some(found)
}

/// The duration field of a `mvhd`/`mdhd` (`track` false) or `tkhd` (`track` true) box.
fn duration_field(data: &[u8], start: usize, track: bool) -> Option<(u64, u64)> {
    let version = *data.get(start + 8)?;
    let (offset, length) = match (version, track) {
        // Box header (8), version and flags (4), then the times; `tkhd` adds a track ID and a
        // reserved word before its duration, `mvhd`/`mdhd` a timescale.
        (0, false) => (start + 24, 4),
        (1, false) => (start + 32, 8),
        (0, true) => (start + 28, 4),
        (1, true) => (start + 36, 8),
        _ => return None,
    };
    data.get(offset..offset + length)?;
    Some((offset as u64, length as u64))
}

/// Finds the duration fields to clear in a fragmented MP4 that starts with `head`.
pub(crate) fn header(head: &[u8]) -> Header {
    // Top-level boxes up to and including `moov` (normally `ftyp` then `moov`, under 1 KiB).
    let mut at = 0;
    loop {
        if at + 8 > head.len() {
            return need_more(head);
        }
        let Some(size) = u32_at(head, at) else { return need_more(head) };
        let size = match size {
            1 => match u64_at(head, at + 8).and_then(|size| usize::try_from(size).ok()) {
                Some(size) => size,
                None => return need_more(head),
            },
            size => size as usize,
        };
        if size < 8 || &head[at + 4..at + 8] == b"mdat" || &head[at + 4..at + 8] == b"moof" {
            return Header::Fields(Vec::new()); // media before any header: not one to fix
        }
        if &head[at + 4..at + 8] != b"moov" {
            at += size;
            continue;
        }
        if at + size > head.len() {
            return need_more(head);
        }
        return Header::Fields(moov_fields(head, at + 8, at + size).unwrap_or_default());
    }
}

fn need_more(head: &[u8]) -> Header {
    if head.len() >= HEADER_LIMIT {
        Header::Fields(Vec::new())
    } else {
        Header::NeedMore
    }
}

fn moov_fields(data: &[u8], start: usize, end: usize) -> Option<Vec<(u64, u64)>> {
    let children = boxes(data, start, end)?;
    // Only fragmented files (with `mvex`) are counted twice; a plain MP4 is left alone.
    if !children.iter().any(|(kind, ..)| kind == b"mvex") {
        return Some(Vec::new());
    }
    let mut fields = Vec::new();
    for (kind, from, to) in &children {
        match kind {
            b"mvhd" => fields.push(duration_field(data, *from, false)?),
            b"trak" => {
                for (kind, from, to) in boxes(data, from + 8, *to)? {
                    match &kind {
                        b"tkhd" => fields.push(duration_field(data, from, true)?),
                        b"mdia" => {
                            for (kind, from, _) in boxes(data, from + 8, to)? {
                                if &kind == b"mdhd" {
                                    fields.push(duration_field(data, from, false)?);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Some(fields)
}

/// Zeroes the parts of `fields` that fall inside `chunk`, which starts at byte `offset`.
pub(crate) fn patch(chunk: &mut [u8], offset: u64, fields: &[(u64, u64)]) {
    let end = offset + chunk.len() as u64;
    for &(start, length) in fields {
        let (from, to) = (start.max(offset), (start + length).min(end));
        if from < to {
            chunk[(from - offset) as usize..(to - offset) as usize].fill(0);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }

    /// A version-0 `mvhd`/`mdhd`-shaped box: flags, two times, timescale, duration, padding.
    fn header_box(kind: &[u8; 4], duration: u32, extra: usize) -> Vec<u8> {
        let mut body = vec![0; 12];
        body.extend_from_slice(&44_100u32.to_be_bytes());
        body.extend_from_slice(&duration.to_be_bytes());
        body.extend(std::iter::repeat_n(0, extra));
        boxed(kind, &body)
    }

    fn tkhd(duration: u32) -> Vec<u8> {
        let mut body = vec![0; 20];
        body.extend_from_slice(&duration.to_be_bytes());
        body.extend(std::iter::repeat_n(0, 60));
        boxed(b"tkhd", &body)
    }

    /// ftyp + moov (mvhd, mvex?, trak(tkhd, mdia(mdhd))) + moof + mdat, like YouTube's itag 140.
    pub(crate) fn sample(fragmented: bool) -> Vec<u8> {
        let duration = 11_790_266;
        let mut moov = header_box(b"mvhd", duration, 80);
        if fragmented {
            moov.extend(boxed(b"mvex", &boxed(b"trex", &[0; 24])));
        }
        let mdia = [header_box(b"mdhd", duration, 4), boxed(b"hdlr", &[0; 30])].concat();
        moov.extend(boxed(b"trak", &[tkhd(duration), boxed(b"mdia", &mdia)].concat()));
        [
            boxed(b"ftyp", b"dash\0\0\0\0iso6mp41"),
            boxed(b"moov", &moov),
            boxed(b"moof", &[0; 40]),
            boxed(b"mdat", &[7; 64]),
        ]
        .concat()
    }

    #[test]
    fn finds_and_clears_the_three_durations_of_a_fragmented_file() {
        let file = sample(true);
        let Header::Fields(fields) = header(&file) else { panic!("complete header") };
        assert_eq!(fields.len(), 3);
        let mut patched = file.clone();
        patch(&mut patched, 0, &fields);
        assert_eq!(header(&patched), Header::Fields(fields.clone()));
        for &(start, length) in &fields {
            assert!(patched[start as usize..(start + length) as usize].iter().all(|&b| b == 0));
            assert_eq!(&file[start as usize..start as usize + 4], &11_790_266u32.to_be_bytes());
        }
        // Nothing else changes.
        let changed = file.iter().zip(&patched).filter(|(a, b)| a != b).count();
        assert!(changed > 0 && changed <= 12);
        assert_eq!(file.len(), patched.len());
    }

    #[test]
    fn leaves_a_plain_mp4_alone() {
        assert_eq!(header(&sample(false)), Header::Fields(Vec::new()));
    }

    #[test]
    fn waits_for_the_whole_header_and_gives_up_on_other_data() {
        let file = sample(true);
        assert_eq!(header(&file[..2]), Header::NeedMore);
        assert_eq!(header(&file[..60]), Header::NeedMore);
        assert_eq!(header(b"ID3\x04\0\0\0\0\0\0"), Header::NeedMore);
        assert_eq!(header(&vec![0xff; HEADER_LIMIT]), Header::Fields(Vec::new()));
        assert_eq!(header(&boxed(b"mdat", &[1; 32])), Header::Fields(Vec::new()));
    }

    #[test]
    fn patches_across_chunk_boundaries() {
        let file = sample(true);
        let Header::Fields(fields) = header(&file) else { panic!() };
        let mut whole = file.clone();
        patch(&mut whole, 0, &fields);
        // The same result when the bytes arrive in uneven pieces.
        let mut pieces = Vec::new();
        for (index, piece) in file.chunks(7).enumerate() {
            let mut piece = piece.to_vec();
            patch(&mut piece, (index * 7) as u64, &fields);
            pieces.extend(piece);
        }
        assert_eq!(pieces, whole);
    }
}
