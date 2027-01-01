//! Deadline-based pipe I/O. Cancellation completes before buffers are released.
use std::{
    ffi::c_void,
    fs::File,
    io,
    os::windows::io::AsRawHandle,
    time::{Duration, Instant},
};
use windows::Win32::{Foundation::STATUS_PENDING, System::IO::OVERLAPPED};
type Raw = *mut c_void;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(attributes: Raw, manual: i32, initial: i32, name: *const u16) -> Raw;
    fn CloseHandle(handle: Raw) -> i32;
    fn WaitForSingleObject(handle: Raw, milliseconds: u32) -> u32;
    fn ReadFile(file: Raw, bytes: Raw, size: u32, count: *mut u32, overlap: *mut OVERLAPPED)
        -> i32;
    fn WriteFile(
        file: Raw,
        bytes: *const c_void,
        size: u32,
        count: *mut u32,
        overlap: *mut OVERLAPPED,
    ) -> i32;
    fn GetOverlappedResult(file: Raw, overlap: *mut OVERLAPPED, count: *mut u32, wait: i32) -> i32;
    fn CancelIoEx(file: Raw, overlap: *mut OVERLAPPED) -> i32;
}
/// How long to watch for a reply before blocking. The core answers most keys within this time, and being woken
/// from a blocking wait costs about as much again.
const SPIN: Duration = Duration::from_micros(200);
/// Most replies fit here and arrive with one read.
const FIRST_READ: usize = 8 * 1024;
struct Event(Raw);
// SAFETY: An event handle may be used from any thread; `Pipe` is not `Sync`, so one transfer uses it at a time.
unsafe impl Send for Event {}
impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub struct Pipe {
    pub file: File,
    /// Signalled by the one transfer in progress.
    event: Event,
}
pub struct SendError {
    pub error: io::Error,
    pub possible: bool,
}
impl Pipe {
    pub fn new(file: File) -> io::Result<Self> {
        // SAFETY: Creates an unnamed event owned by this pipe.
        let event = Event(unsafe { CreateEventW(std::ptr::null_mut(), 1, 0, std::ptr::null()) });
        if event.0.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { file, event })
    }
    fn transfer(&self, bytes: &mut [u8], writing: bool, deadline: Instant) -> io::Result<usize> {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Core request deadline exceeded",
            ));
        }
        unsafe {
            // The transfer resets the event when it starts.
            let mut overlap = OVERLAPPED {
                hEvent: windows::Win32::Foundation::HANDLE(self.event.0),
                ..Default::default()
            };
            let file = self.file.as_raw_handle();
            let mut count = 0;
            let ok = if writing {
                WriteFile(
                    file,
                    bytes.as_ptr().cast(),
                    bytes.len() as u32,
                    &mut count,
                    &mut overlap,
                )
            } else {
                ReadFile(
                    file,
                    bytes.as_mut_ptr().cast(),
                    bytes.len() as u32,
                    &mut count,
                    &mut overlap,
                )
            };
            if ok != 0 {
                return Ok(count as usize);
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(997) {
                return Err(error);
            }
            let spin = Instant::now() + SPIN;
            // The kernel writes the status of the pending transfer, so it is read afresh each time.
            while std::ptr::read_volatile(&overlap.Internal) == STATUS_PENDING.0 as usize
                && Instant::now() < spin
            {
                std::hint::spin_loop();
            }
            let remaining = deadline
                .saturating_duration_since(Instant::now())
                .as_millis()
                .min(u32::MAX as u128 - 1) as u32;
            let wait = WaitForSingleObject(self.event.0, remaining);
            if wait != 0 {
                CancelIoEx(file, &mut overlap);
                // A pending OVERLAPPED and its buffer must outlive cancellation.
                GetOverlappedResult(file, &mut overlap, &mut count, 1);
                return Err(if wait == 258 {
                    io::Error::new(io::ErrorKind::TimedOut, "Core request deadline exceeded")
                } else {
                    io::Error::last_os_error()
                });
            }
            if GetOverlappedResult(file, &mut overlap, &mut count, 0) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(count as usize)
        }
    }
    pub fn read(&self, bytes: &mut [u8], deadline: Instant) -> io::Result<()> {
        let mut at = 0;
        while at < bytes.len() {
            let count = self.transfer(&mut bytes[at..], false, deadline)?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            at += count;
        }
        Ok(())
    }
    pub fn send<T: serde::Serialize>(&self, value: &T, deadline: Instant) -> io::Result<()> {
        self.send_tracked(value, deadline).map_err(|e| e.error)
    }
    pub fn send_tracked<T: serde::Serialize>(
        &self,
        value: &T,
        deadline: Instant,
    ) -> Result<(), SendError> {
        let bytes = serde_json::to_vec(value).map_err(|e| SendError {
            error: e.into(),
            possible: false,
        })?;
        if bytes.len() > 1024 * 1024 {
            return Err(SendError {
                error: io::Error::other("Core message too large"),
                possible: false,
            });
        }
        let mut frame = (bytes.len() as u32).to_le_bytes().to_vec();
        frame.extend(bytes);
        let mut at = 0;
        while at < frame.len() {
            let count = self
                .transfer(&mut frame[at..], true, deadline)
                .map_err(|error| SendError {
                    possible: at != 0 || error.kind() == io::ErrorKind::TimedOut,
                    error,
                })?;
            if count == 0 {
                return Err(SendError {
                    error: io::ErrorKind::WriteZero.into(),
                    possible: at != 0,
                });
            }
            at += count;
        }
        Ok(())
    }
    pub fn receive<T: serde::de::DeserializeOwned>(&self, deadline: Instant) -> io::Result<T> {
        // The core sends nothing between replies, so reading past the size takes only this reply's body.
        let mut frame = [0; FIRST_READ];
        let mut at = 0;
        while at < 4 {
            let count = self.transfer(&mut frame[at..], false, deadline)?;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            at += count;
        }
        let (size, body) = frame[..at].split_at(4);
        let size = u32::from_le_bytes(size.try_into().unwrap()) as usize;
        if size > 1024 * 1024 || body.len() > size {
            return Err(io::Error::other("Core message has a wrong size"));
        }
        if body.len() == size {
            return Ok(serde_json::from_slice(body)?);
        }
        let mut bytes = body.to_vec();
        bytes.resize(size, 0);
        self.read(&mut bytes[at - 4..], deadline)?;
        Ok(serde_json::from_slice(&bytes)?)
    }
}
