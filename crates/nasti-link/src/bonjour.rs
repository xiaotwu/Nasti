//! Announces the listener on the local network, through the system's own Bonjour.
use std::{ffi::{c_char, c_void, CString}, io, ptr};

type Service = *mut c_void;

extern "C" {
    fn DNSServiceRegister(
        service: *mut Service, flags: u32, interface: u32, name: *const c_char, kind: *const c_char,
        domain: *const c_char, host: *const c_char, port: u16, text_length: u16, text: *const c_void,
        callback: *const c_void, context: *mut c_void,
    ) -> i32;
    fn DNSServiceRefDeallocate(service: Service);
}

/// Announced until dropped.
pub(crate) struct Announced(Service);

// The reference is only kept, and given back once.
unsafe impl Send for Announced {}
unsafe impl Sync for Announced {}

impl Drop for Announced {
    fn drop(&mut self) {
        unsafe { DNSServiceRefDeallocate(self.0) };
    }
}

pub(crate) fn announce(name: &str, id: &str, port: u16) -> io::Result<Announced> {
    // A name on the network is at most 63 bytes.
    let mut end = name.len().min(63);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let name = CString::new(name[..end].replace('\0', ""))?;
    let entry = format!("id={id}");
    let mut text = vec![u8::try_from(entry.len()).map_err(io::Error::other)?];
    text.extend_from_slice(entry.as_bytes());
    let mut service = ptr::null_mut();
    let error = unsafe {
        DNSServiceRegister(&mut service, 0, 0, name.as_ptr(), c"_nasti._tcp".as_ptr(), ptr::null(), ptr::null(),
            port.to_be(), text.len() as u16, text.as_ptr().cast(), ptr::null(), ptr::null_mut())
    };
    if error != 0 {
        return Err(io::Error::other(format!("Bonjour error {error}")));
    }
    Ok(Announced(service))
}
