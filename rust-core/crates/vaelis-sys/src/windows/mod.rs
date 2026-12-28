use std::{
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null, null_mut},
};
use vaelis_model::{Error, Result};
use windows_sys::Win32::{Foundation::*, Security::*, System::Threading::*};

mod dns;
mod job;
mod private;
mod proxy;
use crate::network::Setting;
pub(super) use dns::{adapter_dns, dns_plan};
pub use dns::{default_interface, dns_supported};
pub(super) use job::{Job, usage};
pub(super) use private::{
    check_open_file, check_private, commit_file, create_private, protect, unprotect,
};
pub(super) use proxy::{notify_proxy, proxy_plan};
pub(super) fn read(key: &Setting) -> Result<Setting> {
    match key {
        Setting::Proxy(p) => proxy::read_proxy(&p.connection).map(Setting::Proxy),
        Setting::Dns { guid, ipv6, .. } => dns::read(*guid, *ipv6),
    }
}
pub(super) fn write(value: &Setting) -> Result<()> {
    match value {
        Setting::Proxy(p) => proxy::write_proxy(p),
        Setting::Dns {
            guid,
            ipv6,
            servers,
        } => dns::write(*guid, *ipv6, servers),
    }
}

const DENY: Error = Error::PermissionDenied;
const FAIL: Error = Error::Unavailable;

fn wide(s: &str) -> Result<Vec<u16>> {
    if s.contains('\0') || s.len() > 131072 {
        return Err(Error::InvalidInput);
    }
    Ok(s.encode_utf16().chain([0]).collect())
}
fn path_wide(p: &Path) -> Result<Vec<u16>> {
    let native = vaelis_model::host_path(p).map_err(|e| match e {
        Error::LimitExceeded => Error::LimitExceeded,
        _ => DENY,
    })?;
    Ok(native.as_os_str().encode_wide().chain([0]).collect())
}

/// # Safety
/// The input is null or a valid NUL-terminated UTF-16 pointer from the OS.
unsafe fn from_wide(ptr: *const u16) -> Result<String> {
    if ptr.is_null() {
        return Ok(String::new());
    }
    let mut n = 0;
    // SAFETY: The caller owns the returned API allocation through this call.
    unsafe {
        while n < 32768 && *ptr.add(n) != 0 {
            n += 1;
        }
        if n == 32768 {
            return Err(FAIL);
        }
        String::from_utf16(std::slice::from_raw_parts(ptr, n)).map_err(|_| FAIL)
    }
}

fn token() -> Result<OwnedHandle> {
    let mut handle = null_mut();
    // SAFETY: Request a query-only handle and transfer exactly one successful open.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut handle) == 0 {
            return Err(DENY);
        }
        Ok(OwnedHandle::from_raw_handle(handle))
    }
}

pub fn privileged() -> bool {
    let Ok(token) = token() else { return false };
    let mut value = TOKEN_ELEVATION::default();
    let mut size = 0;
    // SAFETY: The output and byte length match the requested information class.
    unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenElevation,
            (&raw mut value).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        ) != 0
            && value.TokenIsElevated != 0
    }
}

pub fn proxy_supported() -> bool {
    true
}

pub(super) struct Lock {
    handle: OwnedHandle,
    // Win32 mutex ownership belongs to a thread.
    _local: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl Lock {
    pub(super) fn acquire() -> Result<Self> {
        let name = wide(r"Local\Vaelis.SystemProxyOwnership.v2")?;
        // SAFETY: The name is NUL-terminated. An acquired handle is closed on
        // every error path. The guard is !Send so Drop releases on this thread.
        unsafe {
            let h = CreateMutexW(null(), 0, name.as_ptr());
            if h.is_null() {
                return Err(DENY);
            }
            let handle = OwnedHandle::from_raw_handle(h);
            match WaitForSingleObject(h, 0) {
                WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self {
                    handle,
                    _local: std::marker::PhantomData,
                }),
                _ => Err(Error::Busy),
            }
        }
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: Only a successful wait constructs this thread-bound lock.
        unsafe {
            ReleaseMutex(self.handle.as_raw_handle());
        }
    }
}

fn read_hklm_string(subkey: &str, value_name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let key = wide(subkey).ok()?;
    let val = wide(value_name).ok()?;
    let mut size: u32 = 0;
    // SAFETY: Querying required buffer length with null output pointer.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            &mut size,
        )
    };
    if rc != ERROR_SUCCESS || !(2..=4096).contains(&size) {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    // SAFETY: Buffer size matches the byte capacity passed to RegGetValueW.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16(&buf[..len]).ok()?;
    let cleaned: String = s
        .trim()
        .chars()
        .filter(|c| !c.is_control() && c.is_ascii())
        .take(128)
        .collect();
    (!cleaned.is_empty()).then_some(cleaned)
}

pub fn device_info() -> Option<crate::DeviceInfo> {
    let hwid = read_hklm_string(r"SOFTWARE\Microsoft\Cryptography", "MachineGuid")?;
    let build = read_hklm_string(
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        "CurrentBuildNumber",
    )
    .unwrap_or_else(|| "0".into());
    let os_version = format!("10.0.{build}");
    let sys_model = read_hklm_string(r"HARDWARE\DESCRIPTION\System\BIOS", "SystemProductName");
    let board = read_hklm_string(r"HARDWARE\DESCRIPTION\System\BIOS", "BaseBoardProduct");
    let model = match (sys_model, board) {
        (Some(m), Some(b)) if m != b => format!("{m}/{b}"),
        (Some(m), _) => m,
        (None, Some(b)) => b,
        (None, None) => "Windows PC".into(),
    };
    let model: String = model.chars().take(128).collect();
    Some(crate::DeviceInfo {
        hwid: vaelis_model::Secret(hwid),
        os: "Windows".into(),
        os_version,
        model,
    })
}
