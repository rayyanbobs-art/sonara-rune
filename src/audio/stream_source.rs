use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use reqwest::blocking::Client;
use symphonia::core::io::MediaSource;

pub fn shared_http_client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(6))
        .tcp_keepalive(Duration::from_secs(30))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36")
        .build()
        .unwrap_or_else(|_| Client::new())
}

struct StreamBuf {
    data: Vec<u8>,
    total_len: Option<u64>,
    eof: bool,
    error: Option<String>,
    /// Extra out-of-order range window cached when MP4/ID3 readers jump near EOF before
    /// the progressive stream reaches it.
    tail_window: Option<(u64, Vec<u8>)>,
}

/// Progressive HTTP `MediaSource` that begins yielding audio frames as soon as the first
/// kilobytes arrive, while supporting fast tail-range reads and instant track-skip cancellation.
pub struct ProgressiveHttpSource {
    state: Arc<(Mutex<StreamBuf>, Condvar)>,
    cancel: Arc<AtomicBool>,
    client: Client,
    url: String,
    pos: u64,
    total_len: Option<u64>,
}

impl ProgressiveHttpSource {
    pub fn open(url: String, cancel: Arc<AtomicBool>) -> Result<Self, String> {
        let client = shared_http_client();
        let resp = client
            .get(&url)
            .send()
            .map_err(|e| format!("HTTP connect failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP status {}", resp.status()));
        }
        let total_len = resp.content_length();
        let state = Arc::new((
            Mutex::new(StreamBuf {
                data: Vec::with_capacity(total_len.unwrap_or(512 * 1024).min(8 * 1024 * 1024) as usize),
                total_len,
                eof: false,
                error: None,
                tail_window: None,
            }),
            Condvar::new(),
        ));

        let bg_state = Arc::clone(&state);
        let bg_cancel = Arc::clone(&cancel);
        std::thread::Builder::new()
            .name("sonara-http-stream".into())
            .spawn(move || {
                let mut reader = resp;
                let mut chunk = vec![0u8; 32 * 1024];
                loop {
                    if bg_cancel.load(Ordering::Relaxed) {
                        let (lock, cv) = &*bg_state;
                        let mut guard = lock.lock().unwrap();
                        guard.eof = true;
                        cv.notify_all();
                        break;
                    }
                    match reader.read(&mut chunk) {
                        Ok(0) => {
                            let (lock, cv) = &*bg_state;
                            let mut guard = lock.lock().unwrap();
                            guard.eof = true;
                            if guard.total_len.is_none() {
                                guard.total_len = Some(guard.data.len() as u64);
                            }
                            cv.notify_all();
                            break;
                        }
                        Ok(n) => {
                            let (lock, cv) = &*bg_state;
                            let mut guard = lock.lock().unwrap();
                            guard.data.extend_from_slice(&chunk[..n]);
                            cv.notify_all();
                        }
                        Err(err) => {
                            let (lock, cv) = &*bg_state;
                            let mut guard = lock.lock().unwrap();
                            guard.error = Some(err.to_string());
                            guard.eof = true;
                            cv.notify_all();
                            break;
                        }
                    }
                }
            })
            .map_err(|e| format!("Failed spawning stream reader: {e}"))?;

        Ok(Self {
            state,
            cancel,
            client,
            url,
            pos: 0,
            total_len,
        })
    }

    fn try_fetch_tail_window(&self, start: u64, end_inclusive: u64) -> Option<(u64, Vec<u8>)> {
        let range = format!("bytes={start}-{end_inclusive}");
        let resp = self
            .client
            .get(&self.url)
            .header(reqwest::header::RANGE, range)
            .send()
            .ok()?;
        if !resp.status().is_success() && resp.status().as_u16() != 206 {
            return None;
        }
        let bytes = resp.bytes().ok()?.to_vec();
        Some((start, bytes))
    }
}

impl Drop for ProgressiveHttpSource {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        let (_, cv) = &*self.state;
        cv.notify_all();
    }
}

impl Read for ProgressiveHttpSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Playback cancelled"));
        }

        // Fast-path tail/random seek before progressive buffer has reached `self.pos`.
        {
            let (lock, _) = &*self.state;
            let guard = lock.lock().unwrap();
            let cur_len = guard.data.len() as u64;
            if let Some(total) = guard.total_len {
                if self.pos < total && self.pos > cur_len.saturating_add(65536) {
                    let tail_hit = guard
                        .tail_window
                        .as_ref()
                        .is_some_and(|(w_start, w_bytes)| {
                            self.pos >= *w_start && self.pos < *w_start + w_bytes.len() as u64
                        });
                    if !tail_hit {
                        drop(guard);
                        let win_end = (self.pos + 262_143).min(total.saturating_sub(1));
                        if let Some(fetched) = self.try_fetch_tail_window(self.pos, win_end) {
                            let (lock2, cv2) = &*self.state;
                            let mut g2 = lock2.lock().unwrap();
                            g2.tail_window = Some(fetched);
                            cv2.notify_all();
                        }
                    }
                }
            }
        }

        let (lock, cv) = &*self.state;
        let mut guard = lock.lock().unwrap();
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "Playback cancelled"));
            }

            let cur_len = guard.data.len() as u64;
            if self.pos < cur_len {
                let start = self.pos as usize;
                let avail = (guard.data.len() - start).min(buf.len());
                buf[..avail].copy_from_slice(&guard.data[start..start + avail]);
                self.pos += avail as u64;
                return Ok(avail);
            }

            if let Some((w_start, w_bytes)) = &guard.tail_window {
                let w_end = *w_start + w_bytes.len() as u64;
                if self.pos >= *w_start && self.pos < w_end {
                    let off = (self.pos - *w_start) as usize;
                    let avail = (w_bytes.len() - off).min(buf.len());
                    buf[..avail].copy_from_slice(&w_bytes[off..off + avail]);
                    self.pos += avail as u64;
                    return Ok(avail);
                }
            }

            if guard.eof {
                if let Some(err) = &guard.error {
                    if guard.total_len.is_none_or(|t| self.pos < t) {
                        return Err(io::Error::other(err.clone()));
                    }
                }
                return Ok(0);
            }

            let (next_guard, _) = cv
                .wait_timeout(guard, Duration::from_millis(80))
                .unwrap();
            guard = next_guard;
        }
    }
}

impl Seek for ProgressiveHttpSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let len = {
            let (lock, _) = &*self.state;
            let guard = lock.lock().unwrap();
            guard.total_len.or(self.total_len)
        };
        let target: i64 = match pos {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::Current(delta) => self.pos as i64 + delta,
            SeekFrom::End(delta) => {
                let total = len.ok_or_else(|| {
                    io::Error::new(io::ErrorKind::Unsupported, "SeekFrom::End without Content-Length")
                })?;
                total as i64 + delta
            }
        };
        if target < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Negative seek position"));
        }
        self.pos = target as u64;
        Ok(self.pos)
    }
}

impl MediaSource for ProgressiveHttpSource {
    fn is_seekable(&self) -> bool {
        self.total_len.is_some()
    }

    fn byte_len(&self) -> Option<u64> {
        let (lock, _) = &*self.state;
        lock.lock().unwrap().total_len.or(self.total_len)
    }
}
