//! Reads a media address on the local Range proxy (`http://127.0.0.1:<port>/media/...`) as a
//! seekable byte source for the decoder. Only that proxy is ever read, so a plain HTTP/1.1 client
//! over a loopback socket is enough: each read continues one open `Range` response, and a seek
//! further than a short skip opens a new one.

use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// A forward seek shorter than this is read through rather than reopened.
const SKIP_LIMIT: u64 = 256 * 1024;
/// The proxy may wait on YouTube for a new address: allow it a while.
const READ_TIMEOUT: Duration = Duration::from_secs(20);
const ATTEMPTS: usize = 3;

pub(super) struct HttpSource {
    address: SocketAddr,
    path: String,
    size: u64,
    position: u64,
    body: Option<Body>,
    closed: Closed,
}

/// Whether the player gave up on this media (its reads stop retrying).
pub(super) type Closed = Box<dyn Fn() -> bool + Send + Sync>;

struct Body {
    reader: BufReader<TcpStream>,
    /// Bytes of this response not read yet.
    remaining: u64,
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

/// Splits `http://127.0.0.1:<port>/<path>` into the socket address and the request path.
fn parse(url: &str) -> io::Result<(SocketAddr, String)> {
    let rest = url.strip_prefix("http://127.0.0.1:").ok_or_else(|| invalid("not a local media address"))?;
    let slash = rest.find('/').ok_or_else(|| invalid("no media path"))?;
    let port: u16 = rest[..slash].parse().map_err(|_| invalid("bad port"))?;
    Ok((SocketAddr::from(([127, 0, 0, 1], port)), rest[slash..].to_owned()))
}

impl HttpSource {
    pub(super) fn open(url: &str, closed: Closed) -> io::Result<Self> {
        let (address, path) = parse(url)?;
        let mut source = Self { address, path, size: 0, position: 0, body: None, closed };
        let (body, size) = source.request(0)?;
        source.size = size;
        source.body = Some(body);
        Ok(source)
    }

    /// Opens `Range: bytes=<start>-` and returns the body and the full size of the media.
    fn request(&self, start: u64) -> io::Result<(Body, u64)> {
        let mut last = invalid("media request failed");
        for attempt in 0..ATTEMPTS {
            if (self.closed)() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "closed"));
            }
            match self.request_once(start) {
                Ok(result) => return Ok(result),
                Err(error) => last = error,
            }
            std::thread::sleep(Duration::from_millis(300 * (attempt as u64 + 1)));
        }
        Err(last)
    }

    fn request_once(&self, start: u64) -> io::Result<(Body, u64)> {
        let stream = TcpStream::connect_timeout(&self.address, Duration::from_secs(5))?;
        stream.set_read_timeout(Some(READ_TIMEOUT))?;
        stream.set_nodelay(true)?;
        let request = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nRange: bytes={start}-\r\nConnection: close\r\n\r\n",
            self.path, self.address
        );
        io::Write::write_all(&mut &stream, request.as_bytes())?;
        let mut reader = BufReader::with_capacity(64 * 1024, stream);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let status: u16 = line
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse().ok())
            .ok_or_else(|| invalid("bad response"))?;
        let mut length = None;
        let mut total = None;
        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 {
                return Err(invalid("truncated response"));
            }
            let header = line.trim_end();
            if header.is_empty() {
                break;
            }
            let Some((name, value)) = header.split_once(':') else { continue };
            let value = value.trim();
            if name.eq_ignore_ascii_case("content-length") {
                length = value.parse::<u64>().ok();
            } else if name.eq_ignore_ascii_case("content-range") {
                // bytes <first>-<last>/<size>
                total = value.rsplit('/').next().and_then(|size| size.parse::<u64>().ok());
            }
        }
        let length = length.ok_or_else(|| invalid("no length"))?;
        let size = match status {
            206 => total.ok_or_else(|| invalid("no range"))?,
            200 if start == 0 => length,
            _ => return Err(invalid("media unavailable")),
        };
        Ok((Body { reader, remaining: length }, size))
    }

    fn skip(&mut self, count: u64) -> io::Result<()> {
        let mut left = count;
        let mut scratch = [0u8; 16 * 1024];
        while left > 0 {
            let want = scratch.len().min(left as usize);
            let read = self.read(&mut scratch[..want])?;
            if read == 0 {
                break;
            }
            left -= read as u64;
        }
        Ok(())
    }
}

impl Read for HttpSource {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() || self.position >= self.size {
            return Ok(0);
        }
        if (self.closed)() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "closed"));
        }
        for _ in 0..ATTEMPTS {
            if self.body.as_ref().map_or(true, |body| body.remaining == 0) {
                self.body = Some(self.request(self.position)?.0);
            }
            let body = self.body.as_mut().expect("opened above");
            let want = buffer.len().min(body.remaining as usize);
            match body.reader.read(&mut buffer[..want]) {
                Ok(0) | Err(_) => {
                    // The response ended early (the proxy renewed its address): reopen here.
                    self.body = None;
                }
                Ok(read) => {
                    body.remaining -= read as u64;
                    self.position += read as u64;
                    return Ok(read);
                }
            }
        }
        Err(io::Error::new(io::ErrorKind::UnexpectedEof, "media read failed"))
    }
}

impl Seek for HttpSource {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(offset) => offset as i128,
            SeekFrom::End(offset) => self.size as i128 + offset as i128,
            SeekFrom::Current(offset) => self.position as i128 + offset as i128,
        };
        if target < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before start"));
        }
        let target = (target as u64).min(self.size);
        if target == self.position {
            return Ok(target);
        }
        if target > self.position && target - self.position <= SKIP_LIMIT && self.body.is_some() {
            self.skip(target - self.position)?;
            if self.position == target {
                return Ok(target);
            }
        }
        self.body = None;
        self.position = target;
        Ok(target)
    }
}

impl symphonia::core::io::MediaSource for HttpSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.size)
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn only_local_addresses_parse() {
        let (address, path) = parse("http://127.0.0.1:10242/media/a/b").unwrap();
        assert_eq!(address.port(), 10242);
        assert_eq!(path, "/media/a/b");
        assert!(parse("http://example.com/media").is_err());
        assert!(parse("http://127.0.0.1:x/media").is_err());
    }
}

/// The length a fragmented MP4 states in its segment index (`sidx`), from the first bytes of the
/// file. The local proxy clears the header's own durations (see `nasti_media`'s `mp4_duration`),
/// but leaves the index, so this is where a DASH stream's length is read.
pub(super) fn sidx_duration_ms(head: &[u8]) -> Option<u64> {
    let u32_at = |at: usize| Some(u32::from_be_bytes(head.get(at..at + 4)?.try_into().ok()?));
    let mut at = 0usize;
    while at + 8 <= head.len() {
        let size = u32_at(at)? as usize;
        let kind = head.get(at + 4..at + 8)?;
        if kind == b"sidx" {
            let version = *head.get(at + 8)?;
            let timescale = u64::from(u32_at(at + 16)?);
            let mut cursor = at + 20 + if version == 0 { 8 } else { 16 };
            let count = u16::from_be_bytes(head.get(cursor + 2..cursor + 4)?.try_into().ok()?);
            cursor += 4;
            let mut total = 0u64;
            for _ in 0..count {
                total += u64::from(u32_at(cursor + 4)?);
                cursor += 12;
            }
            return (timescale > 0 && total > 0).then(|| total * 1000 / timescale);
        }
        if size < 8 {
            return None;
        }
        at += size;
    }
    None
}

#[cfg(test)]
mod sidx_tests {
    use super::sidx_duration_ms;

    fn sidx(timescale: u32, durations: &[u32]) -> Vec<u8> {
        let mut body = vec![0u8, 0, 0, 0]; // version 0, flags
        body.extend(1u32.to_be_bytes()); // reference id
        body.extend(timescale.to_be_bytes());
        body.extend(0u32.to_be_bytes()); // earliest presentation time
        body.extend(0u32.to_be_bytes()); // first offset
        body.extend(0u16.to_be_bytes());
        body.extend((durations.len() as u16).to_be_bytes());
        for duration in durations {
            body.extend(100u32.to_be_bytes());
            body.extend(duration.to_be_bytes());
            body.extend(0x9000_0000u32.to_be_bytes());
        }
        let mut boxed = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        boxed.extend(b"sidx");
        boxed.extend(body);
        boxed
    }

    #[test]
    fn reads_the_index_after_the_header() {
        let mut file = vec![0, 0, 0, 16];
        file.extend(b"ftypdash");
        file.extend([0, 0, 0, 0]);
        file.extend([0, 0, 0, 8]);
        file.extend(b"moov");
        file.extend(sidx(44_100, &[441_000, 441_000, 22_050]));
        assert_eq!(sidx_duration_ms(&file), Some(20_500));
        assert_eq!(sidx_duration_ms(&file[..20]), None);
    }
}
