//! An optional local Windows performance counter. Remote paths and wildcard instances are refused.
pub fn validate_path(s: &str) -> Result<(), String> {
    if s.len() > 240
        || !s.starts_with('\\')
        || s.starts_with("\\\\")
        || s.matches('\\').count() < 2
        || s.contains(['*', '?', '\0', '\n', '\r'])
    {
        return Err(
            "Use a local English PDH path, e.g. \\Memory\\Available MBytes (no wildcard).".into(),
        );
    }
    Ok(())
}

#[cfg(windows)]
pub struct Counter {
    query: isize,
    handle: isize,
}
#[cfg(windows)]
impl Counter {
    pub fn open(path: &str) -> Result<Self, String> {
        use windows_sys::Win32::System::Performance::{
            PdhAddEnglishCounterW, PdhCloseQuery, PdhOpenQueryW,
        };
        validate_path(path)?;
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        // SAFETY: PDH owns the returned handles. The null data-source means real-time local collection.
        // UTF-16 path is NUL-terminated and lives through the call.
        unsafe {
            let mut query = 0;
            let status = PdhOpenQueryW(std::ptr::null(), 0, &mut query);
            if status != 0 {
                return Err(format!("PDH open failed: 0x{status:08X}"));
            }
            let mut handle = 0;
            let status = PdhAddEnglishCounterW(query, wide.as_ptr(), 0, &mut handle);
            if status != 0 {
                PdhCloseQuery(query);
                return Err(format!("PDH counter unavailable: 0x{status:08X}"));
            }
            Ok(Self { query, handle })
        }
    }
    pub fn sample(&mut self) -> Option<f64> {
        use windows_sys::Win32::System::Performance::{
            PdhCollectQueryData, PdhGetFormattedCounterValue, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE,
        };
        // SAFETY: query and counter are owned by self; result is initialized and read only after status success.
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let mut data: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
            if PdhGetFormattedCounterValue(
                self.handle,
                PDH_FMT_DOUBLE | 0x0000_8000, // PDH_FMT_NOCAP100 from pdh.h
                std::ptr::null_mut(),
                &mut data,
            ) != 0
                || !matches!(data.CStatus, 0 | 1)
            {
                return None;
            }
            let value = data.Anonymous.doubleValue;
            value.is_finite().then_some(value)
        }
    }
}
#[cfg(windows)]
impl Drop for Counter {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::System::Performance::PdhCloseQuery(self.query);
        }
    }
}

#[cfg(not(windows))]
pub struct Counter;
#[cfg(not(windows))]
impl Counter {
    pub fn open(_: &str) -> Result<Self, String> {
        Err("Native PDH counters are available on Windows only.".into())
    }
    pub fn sample(&mut self) -> Option<f64> {
        None
    }
}
