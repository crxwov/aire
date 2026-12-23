//! Lock-free background bridge sending processed 48 kHz mono `f32` audio
//! to the native Windows virtual microphone driver (`\\.\AireVirtualMic`).
//!
//! Real-time CPAL callbacks only push samples into an `rtrb` ring buffer;
//! all Win32 `DeviceIoControl` syscalls run on a dedicated writer thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};

const VMIC_RING_CAPACITY: usize = 16_384;
const VMIC_CHUNK_SAMPLES: usize = 480; // 10 ms at 48 kHz

#[cfg(target_os = "windows")]
const IOCTL_AIRE_VMIC_WRITE_AUDIO: u32 = (0x0000_001D << 16) | (0x0002 << 14) | (0x0801 << 2);

pub struct VmicBridge {
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for VmicBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VmicBridge")
            .field("active", &self.worker.is_some())
            .finish()
    }
}

impl VmicBridge {
    /// Spawn a background writer thread connected to `\\.\AireVirtualMic`.
    /// Returns `None` if the native driver is not installed/running.
    pub fn try_start() -> Option<(Self, Producer<f32>)> {
        #[cfg(target_os = "windows")]
        {
            use std::ffi::c_void;
            use std::os::windows::ffi::OsStrExt;
            use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

            // SAFETY: We open the standard Win32 device handle with CreateFileW and wrap it
            // immediately in OwnedHandle so it is guaranteed to be closed on drop.
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn CreateFileW(
                    lpFileName: *const u16,
                    dwDesiredAccess: u32,
                    dwShareMode: u32,
                    lpSecurityAttributes: *const c_void,
                    dwCreationDisposition: u32,
                    dwFlagsAndAttributes: u32,
                    hTemplateFile: *mut c_void,
                ) -> *mut c_void;

                fn DeviceIoControl(
                    hDevice: *mut c_void,
                    dwIoControlCode: u32,
                    lpInBuffer: *const c_void,
                    nInBufferSize: u32,
                    lpOutBuffer: *mut c_void,
                    nOutBufferSize: u32,
                    lpBytesReturned: *mut u32,
                    lpOverlapped: *mut c_void,
                ) -> i32;
            }

            const GENERIC_WRITE: u32 = 0x4000_0000;
            const FILE_SHARE_READ_WRITE: u32 = 0x0000_0003;
            const OPEN_EXISTING: u32 = 3;
            const INVALID_HANDLE_VALUE: isize = -1;

            let wide: Vec<u16> = std::ffi::OsStr::new(r"\\.\AireVirtualMic")
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();

            let raw = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_WRITE,
                    FILE_SHARE_READ_WRITE,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                )
            };
            if raw.is_null() || (raw as isize) == INVALID_HANDLE_VALUE {
                return None;
            }
            let handle = unsafe { OwnedHandle::from_raw_handle(raw) };

            let (tx, mut rx): (Producer<f32>, Consumer<f32>) = RingBuffer::new(VMIC_RING_CAPACITY);
            let stop_flag = Arc::new(AtomicBool::new(false));
            let stop_clone = Arc::clone(&stop_flag);

            let worker = thread::Builder::new()
                .name("aire-vmic-writer".to_string())
                .spawn(move || {
                    let mut chunk = [0.0_f32; VMIC_CHUNK_SAMPLES];
                    while !stop_clone.load(Ordering::Relaxed) {
                        let avail = rx.slots();
                        if avail == 0 {
                            thread::sleep(Duration::from_millis(2));
                            continue;
                        }
                        let count = avail.min(VMIC_CHUNK_SAMPLES);
                        for slot in chunk.iter_mut().take(count) {
                            *slot = rx.pop().unwrap_or(0.0);
                        }
                        let mut returned = 0_u32;
                        let bytes = (count * std::mem::size_of::<f32>()) as u32;
                        // SAFETY: `handle` is a valid open device handle for the entire thread
                        // lifetime; `chunk[..count]` is valid initialized memory of size `bytes`.
                        let ok = unsafe {
                            DeviceIoControl(
                                handle.as_raw_handle(),
                                IOCTL_AIRE_VMIC_WRITE_AUDIO,
                                chunk.as_ptr().cast::<c_void>(),
                                bytes,
                                std::ptr::null_mut(),
                                0,
                                &mut returned,
                                std::ptr::null_mut(),
                            )
                        };
                        if ok == 0 {
                            break;
                        }
                    }
                })
                .ok()?;

            Some((
                Self {
                    stop_flag,
                    worker: Some(worker),
                },
                tx,
            ))
        }

        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    }
}

impl Drop for VmicBridge {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}
