//! Audited Win32 handle boundary: pipe ACL grants only the process token user.
use std::{
    ffi::c_void,
    fs::File,
    io,
    os::windows::io::{AsRawHandle, FromRawHandle},
    ptr,
};
type Handle = *mut c_void;
// Individual nonblocking operations must make progress independently of frame
// length and pipe quota. Framing stays in protocol::send/receive_bounded.
const IO_CHUNK: usize = 4096;
#[cfg(test)]
#[path = "windows_pipe_frame_tests.rs"]
mod frame_tests;
#[repr(C)]
struct SecurityAttributes {
    length: u32,
    descriptor: *mut c_void,
    inherit: i32,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn LocalFree(memory: Handle) -> Handle;
    fn CreateNamedPipeW(
        name: *const u16,
        open: u32,
        mode: u32,
        instances: u32,
        out_size: u32,
        in_size: u32,
        timeout: u32,
        security: *const SecurityAttributes,
    ) -> Handle;
    fn PeekNamedPipe(
        pipe: Handle,
        buffer: Handle,
        size: u32,
        read: *mut u32,
        available: *mut u32,
        left: *mut u32,
    ) -> i32;
    fn SetNamedPipeHandleState(
        pipe: Handle,
        mode: *const u32,
        collection: *const u32,
        timeout: *const u32,
    ) -> i32;
    fn ConnectNamedPipe(pipe: Handle, overlapped: Handle) -> i32;
    fn WaitNamedPipeW(name: *const u16, timeout: u32) -> i32;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        security: Handle,
        creation: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    fn GetTokenInformation(
        token: Handle,
        class: u32,
        buffer: Handle,
        length: u32,
        required: *mut u32,
    ) -> i32;
    fn ConvertSidToStringSidW(sid: Handle, text: *mut *mut u16) -> i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        text: *const u16,
        revision: u32,
        descriptor: *mut Handle,
        size: *mut u32,
    ) -> i32;
}
pub(in crate::daemon) struct Stream {
    file: File,
    deadline: std::time::Instant,
}
impl Stream {
    fn new(file: File) -> io::Result<Self> {
        let mode = 1; // PIPE_NOWAIT, byte mode unchanged.
        if unsafe { SetNamedPipeHandleState(file.as_raw_handle(), &mode, ptr::null(), ptr::null()) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            file,
            deadline: std::time::Instant::now() + std::time::Duration::from_secs(20),
        })
    }
    fn remaining(&self) -> io::Result<()> {
        if std::time::Instant::now() >= self.deadline {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "daemon transport deadline expired",
            ))
        } else {
            Ok(())
        }
    }
}
impl io::Read for Stream {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        loop {
            self.remaining()?;
            let mut available = 0;
            if unsafe {
                PeekNamedPipe(
                    self.file.as_raw_handle(),
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    &mut available,
                    ptr::null_mut(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            if available == 0 {
                std::thread::sleep(std::time::Duration::from_millis(2));
                continue;
            }
            // Consume only bytes the pipe actually advertised. A large frame
            // does not turn this nonblocking operation into a full-frame read.
            let length = bytes.len().min(available as usize).min(IO_CHUNK);
            match io::Read::read(&mut self.file, &mut bytes[..length]) {
                Ok(0) => std::thread::sleep(std::time::Duration::from_millis(2)),
                Err(error) if matches!(error.raw_os_error(), Some(232 | 536)) => {
                    std::thread::sleep(std::time::Duration::from_millis(2))
                }
                result => return result,
            }
        }
    }
}
impl io::Write for Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.is_empty() {
            return Ok(0);
        }
        loop {
            self.remaining()?;
            let chunk = &bytes[..bytes.len().min(IO_CHUNK)];
            match io::Write::write(&mut self.file, chunk) {
                // PIPE_NOWAIT reports a full pipe quota as zero bytes written: the peer is alive and slow, try again.
                // A closed peer can also read as zero bytes written: peek to tell a slow client from a departed one.
                Ok(0) if !peer_alive(self) => {
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "daemon peer closed the pipe"))
                }
                Ok(0) => std::thread::sleep(std::time::Duration::from_millis(2)),
                // ERROR_NO_DATA (232), ERROR_BROKEN_PIPE (109) and ERROR_PIPE_NOT_CONNECTED (233) on a write mean the peer closed
                // its end; it never comes back. Retrying them held a departed client's request (its slot, permit and memory
                // claim) until the 30-min build deadline. ERROR_PIPE_LISTENING (536) is an instance with no client at all.
                Err(error) if matches!(error.raw_os_error(), Some(109 | 232 | 233 | 536)) => {
                    return Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        format!("daemon peer closed the pipe ({error})"),
                    ))
                }
                result => return result,
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        self.remaining()
    }
}
/// Whether the other end of a connected stream is still there, without consuming anything. A client that exits (Ctrl-C, a run
/// cap, a killed shell) closes its end; PeekNamedPipe on ours then fails with ERROR_BROKEN_PIPE (109) or ERROR_NO_DATA (232).
/// Buffered bytes the client sent before closing still count as alive: they are its request.
pub(in crate::daemon) fn peer_alive(stream: &Stream) -> bool {
    let mut available = 0;
    let ok = unsafe {
        PeekNamedPipe(
            stream.file.as_raw_handle(),
            ptr::null_mut(),
            0,
            ptr::null_mut(),
            &mut available,
            ptr::null_mut(),
        )
    } != 0;
    ok || !matches!(io::Error::last_os_error().raw_os_error(), Some(109 | 232 | 233))
}
pub(in crate::daemon) fn set_timeout(
    stream: &mut Stream,
    timeout: std::time::Duration,
) -> io::Result<()> {
    stream.deadline = std::time::Instant::now()
        .checked_add(timeout)
        .ok_or_else(|| io::Error::other("daemon timeout overflow"))?;
    Ok(())
}
#[derive(Clone)]
pub(in crate::daemon) struct Endpoint {
    name: Vec<u16>,
    sid: String,
}
pub(in crate::daemon) struct Listener {
    endpoint: Endpoint,
    pending: std::sync::Mutex<File>,
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
fn user_sid() -> io::Result<String> {
    unsafe {
        let mut token = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), 8, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let result = (|| {
            let mut required = 0;
            GetTokenInformation(token, 1, ptr::null_mut(), 0, &mut required);
            if required == 0 {
                return Err(io::Error::last_os_error());
            } // usize backing supplies TOKEN_USER pointer alignment.
            let mut buffer =
                vec![0usize; (required as usize).div_ceil(std::mem::size_of::<usize>())];
            if GetTokenInformation(
                token,
                1,
                buffer.as_mut_ptr().cast(),
                required,
                &mut required,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let sid = *(buffer.as_ptr().cast::<Handle>());
            let mut text = ptr::null_mut();
            if ConvertSidToStringSidW(sid, &mut text) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut length = 0;
            while *text.add(length) != 0 {
                length += 1;
            }
            let result = String::from_utf16(std::slice::from_raw_parts(text, length))
                .map_err(io::Error::other);
            LocalFree(text.cast());
            result
        })();
        CloseHandle(token);
        result
    }
}
impl Endpoint {
    pub(in crate::daemon) fn current() -> io::Result<Self> {
        let sid = user_sid()?;
        Ok(Self {
            name: wide(&super::namespace::current_name(&format!(
                r"\\.\pipe\dmbd-{sid}"
            ))?),
            sid,
        })
    }
    pub(in crate::daemon) fn generation(compiler: u128) -> io::Result<Self> {
        let sid = user_sid()?;
        Ok(Self {
            name: wide(&super::namespace::current_generation_name(
                &format!(r"\\.\pipe\dmbd-{sid}"),
                compiler,
            )?),
            sid,
        })
    }
    pub(in crate::daemon) fn discovery() -> io::Result<Self> {
        let sid = user_sid()?;
        Ok(Self {
            name: wide(&super::namespace::current_discovery_name(&format!(
                r"\\.\pipe\dmbd-{sid}"
            ))?),
            sid,
        })
    }
}
/// Uses the same current-user and namespace authority as the live endpoints,
/// without opening a pipe, starting a daemon or changing its lifecycle.
pub(in crate::daemon) fn endpoint_addresses(
    compiler: u128,
    namespace: Option<&std::ffi::OsStr>,
) -> io::Result<(String, String)> {
    let base = format!(r"\\.\pipe\dmbd-{}", user_sid()?);
    Ok((
        super::namespace::generation_name(&base, compiler, namespace)?,
        super::namespace::discovery_name(&base, namespace)?,
    ))
}
pub(in crate::daemon) fn listener(endpoint: &Endpoint) -> io::Result<Listener> {
    let pending = pipe_instance(endpoint, true).map_err(|error| {
        if error.raw_os_error() == Some(5) {
            io::Error::new(
                io::ErrorKind::AddrInUse,
                "daemon endpoint already has a listener",
            )
        } else {
            error
        }
    })?;
    Ok(Listener {
        endpoint: endpoint.clone(),
        pending: std::sync::Mutex::new(pending),
    })
}
pub(in crate::daemon) fn connect(endpoint: &Endpoint) -> io::Result<Stream> {
    // The listener issues its next instance after accepting the previous one.
    // Busy is transient contention, not proof that the existing daemon is absent.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let handle = unsafe {
            CreateFileW(
                endpoint.name.as_ptr(),
                0xc0000000,
                0,
                ptr::null_mut(),
                3,
                0,
                ptr::null_mut(),
            )
        };
        if handle as isize != -1 {
            return Stream::new(unsafe { File::from_raw_handle(handle) });
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(231) {
            // ERROR_PIPE_BUSY only.
            return Err(error);
        }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "existing daemon pipe remained busy",
            ));
        }
        let milliseconds = remaining.as_millis().max(1).min(2000) as u32;
        if unsafe { WaitNamedPipeW(endpoint.name.as_ptr(), milliseconds) } == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(121) {
                // ERROR_SEM_TIMEOUT.
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "existing daemon pipe remained busy",
                ));
            }
            return Err(error);
        }
        // Another client may win the newly available instance. Retry within the
        // same deadline, without autostart or a different endpoint.
    }
}

impl Listener {
    pub(in crate::daemon) fn accept(&self) -> io::Result<Stream> {
        loop {
            if let Some(stream) = self.try_accept()? {
                return Ok(stream);
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    pub(in crate::daemon) fn try_accept(&self) -> io::Result<Option<Stream>> {
        let mut pending = self
            .pending
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if unsafe { ConnectNamedPipe(pending.as_raw_handle(), ptr::null_mut()) } != 0 {
            // PIPE_NOWAIT success means available for a client, not connected.
            // Only ERROR_PIPE_CONNECTED certifies an accepted stream.
            return Ok(None);
        }
        match io::Error::last_os_error().raw_os_error() {
            Some(535) => {}               // Client connected before this poll.
            Some(536) => return Ok(None), // PIPE_NOWAIT listener is pending.
            Some(232) => {
                // A closed client can still have a complete request buffered.
                // Transfer that stream so framing can consume it (or report a
                // truncated request); only an empty disconnected instance is
                // safe to discard before admission.
                let mut available = 0;
                let buffered = unsafe {
                    PeekNamedPipe(
                        pending.as_raw_handle(),
                        ptr::null_mut(),
                        0,
                        ptr::null_mut(),
                        &mut available,
                        ptr::null_mut(),
                    )
                } != 0 && available != 0;
                if !buffered {
                    let next = pipe_instance(&self.endpoint, false)?;
                    drop(std::mem::replace(&mut *pending, next));
                    return Ok(None);
                }
            }
            _ => return Err(io::Error::last_os_error()),
        }
        // Reserve the next instance BEFORE transferring the accepted stream.
        // There is no empty name window in which a second listener can take over.
        let next = pipe_instance(&self.endpoint, false)?;
        let accepted = std::mem::replace(&mut *pending, next);
        Stream::new(accepted).map(Some)
    }
}
fn pipe_instance(endpoint: &Endpoint, first: bool) -> io::Result<File> {
    unsafe {
        let mut descriptor = ptr::null_mut();
        let sddl = wide(&format!("D:P(A;;GA;;;{})", endpoint.sid));
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            ptr::null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let security = SecurityAttributes {
            length: std::mem::size_of::<SecurityAttributes>() as u32,
            descriptor,
            inherit: 0,
        };
        let handle = CreateNamedPipeW(
            endpoint.name.as_ptr(),
            3 | if first { 0x00080000 } else { 0 },
            8 | 1, // PIPE_REJECT_REMOTE_CLIENTS | PIPE_NOWAIT.
            255,
            65536,
            65536,
            0,
            &security,
        );
        LocalFree(descriptor);
        if handle as isize == -1 {
            return Err(io::Error::last_os_error());
        }
        // Prime the nonblocking instance so clients can connect before the
        // service's next poll; accepted streams remain separate handles.
        if ConnectNamedPipe(handle, ptr::null_mut()) == 0
            && !matches!(io::Error::last_os_error().raw_os_error(), Some(535 | 536))
        {
            let error = io::Error::last_os_error();
            CloseHandle(handle);
            return Err(error);
        }
        Ok(File::from_raw_handle(handle))
    }
}

#[repr(C)]
struct MemoryCounters {
    size: u32,
    faults: u32,
    values: [usize; 9],
}
#[link(name = "psapi")]
unsafe extern "system" {
    fn GetProcessMemoryInfo(process: Handle, counters: *mut MemoryCounters, size: u32) -> i32;
}
#[repr(C)]
struct MemoryStatusEx {
    length: u32,
    memory_load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page_file: u64,
    avail_page_file: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32;
}
/// Bound free + standby by remaining process commit. Windows can refuse even
/// small allocations while plenty of physical pages are still available.
pub(in crate::daemon) fn available_physical_bytes() -> Option<u64> {
    unsafe {
        let mut status = MemoryStatusEx {
            length: std::mem::size_of::<MemoryStatusEx>() as u32,
            memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page_file: 0,
            avail_page_file: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        };
        (GlobalMemoryStatusEx(&mut status) != 0).then_some(status.avail_phys.min(status.avail_page_file))
    }
}
/// Query-only peer accounting. No handle or process contents leave this call.
pub(in crate::daemon) fn peer_memory(pid: u32) -> Option<(u64, u64)> {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() { return None; }
        let mut counters = MemoryCounters {
            size: std::mem::size_of::<MemoryCounters>() as u32,
            faults: 0,
            values: [0; 9],
        };
        let ok = GetProcessMemoryInfo(handle, &mut counters, counters.size);
        CloseHandle(handle);
        // PROCESS_MEMORY_COUNTERS_EX: PrivateUsage and WorkingSetSize.
        (ok != 0).then_some((counters.values[8] as u64, counters.values[1] as u64))
    }
}
pub(in crate::daemon) fn private_bytes() -> Option<u64> {
    unsafe {
        let mut counters = MemoryCounters {
            size: std::mem::size_of::<MemoryCounters>() as u32,
            faults: 0,
            values: [0; 9],
        };
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.size) == 0 {
            None
        } else {
            Some(counters.values[8] as u64)
        }
    }
}
#[cfg(test)]
mod acl_tests {
    use super::*;
    #[test]
    fn endpoint_is_derived_from_real_token_sid() {
        let endpoint = Endpoint::current().unwrap();
        assert!(endpoint.sid.starts_with("S-1-"));
        let name = String::from_utf16(&endpoint.name[..endpoint.name.len() - 1]).unwrap();
        assert_eq!(name, format!(r"\\.\pipe\dmbd-{}", endpoint.sid));
    }
    #[test]
    fn busy_existing_pipe_waits_for_next_instance() {
        use std::io::{Read, Write};
        let mut endpoint = Endpoint::current().unwrap();
        endpoint.name = wide(&format!(
            r"\\.\pipe\dmbd-busy-test-{}-{}",
            endpoint.sid,
            std::process::id()
        ));
        let listener = listener(&endpoint).unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let _first = listener.accept().unwrap();
            send.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(100));
            let mut second = listener.accept().unwrap();
            let mut byte = [0];
            second.read_exact(&mut byte).unwrap();
            assert_eq!(byte, [7]);
        });
        let ready = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let _first = loop {
            match connect(&endpoint) {
                Ok(stream) => break stream,
                Err(error)
                    if error.raw_os_error() == Some(2) && std::time::Instant::now() < ready =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(2))
                }
                Err(error) => panic!("first instance unavailable: {error}"),
            }
        };
        receive
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        connect(&endpoint).unwrap().write_all(&[7]).unwrap();
        worker.join().unwrap();
    }
    #[test]
    fn connected_idle_pipe_waits_for_bytes_instead_of_reporting_eof() {
        use std::io::{Read, Write};
        let mut endpoint = Endpoint::current().unwrap();
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        endpoint.name = wide(&format!(
            r"\\.\pipe\dmbd-test-{}-{}-{}",
            endpoint.sid,
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let listener = listener(&endpoint).unwrap();
        let (ack_send, ack_receive) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut stream = listener.accept().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(30));
            stream.write_all(b"bytes").unwrap();
            ack_receive
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap();
        });
        let mut stream = (0..200)
            .find_map(|_| {
                let result = connect(&endpoint).ok();
                if result.is_none() {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                result
            })
            .expect("private test pipe connects");
        set_timeout(&mut stream, std::time::Duration::from_secs(2)).unwrap();
        let mut bytes = [0; 5];
        stream.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"bytes");
        ack_send.send(()).unwrap();
        worker.join().unwrap();
        assert!(stream.read(&mut [0]).is_err());
    }
    #[test]
    fn closed_client_buffer_is_preserved_before_acceptance() {
        use std::io::{Read, Write};
        let mut endpoint = Endpoint::current().unwrap();
        endpoint.name = wide(&format!(
            r"\\.\pipe\dmbd-closed-buffer-{}-{}",
            endpoint.sid,
            std::process::id()
        ));
        let listener = listener(&endpoint).unwrap();
        let mut client = connect(&endpoint).unwrap();
        client.write_all(b"request").unwrap();
        drop(client);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut stream = loop {
            if let Some(stream) = listener.try_accept().unwrap() {
                break stream;
            }
            assert!(std::time::Instant::now() < deadline, "buffered request lost");
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        set_timeout(&mut stream, std::time::Duration::from_secs(2)).unwrap();
        let mut bytes = [0; 7];
        stream.read_exact(&mut bytes).unwrap();
        assert_eq!(&bytes, b"request");
        assert!(stream.read(&mut [0]).is_err());
    }
}
