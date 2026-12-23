//! Lock-free background bridge sending processed 48 kHz mono `f32` audio
//! to the native Windows virtual microphone driver (`\\.\AireVirtualMic`).
//!
//! Real-time CPAL callbacks only push samples into an `rtrb` ring buffer;
//! all resampling to 48 kHz and Win32 `DeviceIoControl` syscalls run on a dedicated writer thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};

const VMIC_RING_CAPACITY: usize = 16_384;
const VMIC_TARGET_SAMPLE_RATE: u32 = 48_000;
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
    /// Resamples incoming audio from `source_sample_rate` to 48 kHz mono `f32`.
    /// Returns `None` if the native driver is not installed/running.
    pub fn try_start(source_sample_rate: u32) -> Option<(Self, Producer<f32>)> {
        #[cfg(target_os = "windows")]
        {
            use std::ffi::c_void;
            use std::os::windows::ffi::OsStrExt;
            use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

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

            // SAFETY: Standard Win32 CreateFileW call; handle is immediately wrapped in OwnedHandle.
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
            let step = (source_sample_rate.max(8_000) as f32) / (VMIC_TARGET_SAMPLE_RATE as f32);

            let worker = thread::Builder::new()
                .name("aire-vmic-writer".to_string())
                .spawn(move || {
                    let mut chunk = [0.0_f32; VMIC_CHUNK_SAMPLES];
                    let mut phase = 0.0_f32;
                    let mut prev = 0.0_f32;
                    let mut curr = 0.0_f32;
                    while !stop_clone.load(Ordering::Relaxed) {
                        if rx.slots() == 0 {
                            thread::sleep(Duration::from_millis(2));
                            continue;
                        }
                        let mut produced = 0usize;
                        if (step - 1.0).abs() < 0.001 {
                            while produced < VMIC_CHUNK_SAMPLES {
                                if let Ok(s) = rx.pop() {
                                    chunk[produced] = s;
                                    produced += 1;
                                } else {
                                    break;
                                }
                            }
                        } else {
                            while produced < VMIC_CHUNK_SAMPLES && rx.slots() > 0 {
                                while phase >= 1.0 {
                                    if let Ok(s) = rx.pop() {
                                        prev = curr;
                                        curr = s;
                                        phase -= 1.0;
                                    } else {
                                        break;
                                    }
                                }
                                if phase >= 1.0 {
                                    break;
                                }
                                chunk[produced] = prev + (curr - prev) * phase;
                                phase += step;
                                produced += 1;
                            }
                        }
                        if produced == 0 {
                            continue;
                        }
                        let mut returned = 0_u32;
                        let bytes = (produced * std::mem::size_of::<f32>()) as u32;
                        // SAFETY: `handle` is valid for thread lifetime; `chunk[..produced]` is initialized.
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
            let _ = source_sample_rate;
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
