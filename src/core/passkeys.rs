//! Discoverable credentials on PIN-protected, external FIDO2 authenticators.
//! libfido2 owns the CTAP protocol. No private key material leaves the device.
use std::ffi::{c_char, c_int, CStr, CString};
use std::ptr::NonNull;
use zeroize::Zeroizing;

#[derive(Clone)]
pub struct Key {
    pub name: String,
    path: CString,
}

#[derive(Clone)]
pub struct Account {
    pub site: String,
    pub user: String,
    id: Vec<u8>,
}

pub type Pin = Zeroizing<Vec<u8>>;
type Result<T> = std::result::Result<T, String>;

// Narrow, typed bindings to the public ABI in fido.h and fido/credman.h.
// Pointers remain on the blocking worker that creates them.
enum Info {}
enum Dev {}
enum RpList {}
enum CredentialList {}
enum Credential {}
#[link(name = "fido2")]
unsafe extern "C" {
    fn fido_init(flags: c_int);
    fn fido_dev_info_new(count: usize) -> *mut Info;
    fn fido_dev_info_free(info: *mut *mut Info, count: usize);
    fn fido_dev_info_manifest(info: *mut Info, count: usize, found: *mut usize) -> c_int;
    fn fido_dev_info_ptr(info: *const Info, index: usize) -> *const Info;
    fn fido_dev_info_path(info: *const Info) -> *const c_char;
    fn fido_dev_info_product_string(info: *const Info) -> *const c_char;
    fn fido_dev_new() -> *mut Dev;
    fn fido_dev_free(dev: *mut *mut Dev);
    fn fido_dev_set_timeout(dev: *mut Dev, ms: c_int) -> c_int;
    fn fido_dev_open(dev: *mut Dev, path: *const c_char) -> c_int;
    fn fido_dev_close(dev: *mut Dev) -> c_int;
    fn fido_dev_has_pin(dev: *const Dev) -> bool;
    fn fido_dev_supports_credman(dev: *const Dev) -> bool;
    fn fido_dev_get_retry_count(dev: *mut Dev, retries: *mut c_int) -> c_int;
    fn fido_credman_rp_new() -> *mut RpList;
    fn fido_credman_rp_free(rps: *mut *mut RpList);
    fn fido_credman_get_dev_rp(dev: *mut Dev, rps: *mut RpList, pin: *const c_char) -> c_int;
    fn fido_credman_rp_count(rps: *const RpList) -> usize;
    fn fido_credman_rp_id(rps: *const RpList, index: usize) -> *const c_char;
    fn fido_credman_rk_new() -> *mut CredentialList;
    fn fido_credman_rk_free(rks: *mut *mut CredentialList);
    fn fido_credman_get_dev_rk(
        dev: *mut Dev,
        rp: *const c_char,
        rks: *mut CredentialList,
        pin: *const c_char,
    ) -> c_int;
    fn fido_credman_rk_count(rks: *const CredentialList) -> usize;
    fn fido_credman_rk(rks: *const CredentialList, index: usize) -> *const Credential;
    fn fido_cred_id_ptr(rk: *const Credential) -> *const u8;
    fn fido_cred_id_len(rk: *const Credential) -> usize;
    fn fido_cred_user_name(rk: *const Credential) -> *const c_char;
    fn fido_cred_display_name(rk: *const Credential) -> *const c_char;
    fn fido_credman_del_dev_rk(
        dev: *mut Dev,
        id: *const u8,
        len: usize,
        pin: *const c_char,
    ) -> c_int;
}

struct Owned<T> {
    ptr: NonNull<T>,
    free: unsafe extern "C" fn(*mut *mut T),
}
impl<T> Owned<T> {
    // SAFETY: callers pair each libfido2 allocation with its matching destructor.
    unsafe fn new(ptr: *mut T, free: unsafe extern "C" fn(*mut *mut T)) -> Result<Self> {
        Ok(Self {
            ptr: NonNull::new(ptr).ok_or("Security key allocation failed.")?,
            free,
        })
    }
    fn ptr(&self) -> *mut T {
        self.ptr.as_ptr()
    }
}
impl<T> Drop for Owned<T> {
    fn drop(&mut self) {
        let mut p = self.ptr();
        // SAFETY: self owns this one allocation, with no outstanding borrows.
        unsafe {
            (self.free)(&mut p);
        }
    }
}

const MAX_KEYS: usize = 32;
unsafe extern "C" fn free_info(p: *mut *mut Info) {
    // SAFETY: all information sets below are allocated with MAX_KEYS slots.
    unsafe {
        fido_dev_info_free(p, MAX_KEYS);
    }
}

fn message(code: c_int) -> Result<()> {
    let err = match code {
        0=>return Ok(()),
        0x31=>"Incorrect PIN. Check it before retrying. Repeated attempts can block the key.",
        0x32=>"The key PIN is blocked. Follow the manufacturer’s recovery instructions.",
        0x34=>"PIN attempts are temporarily blocked. Reconnect the key before trying again.",
        0x35=>"Set up a PIN using the security key’s management utility first.",
        0x2e=>"The passkey is no longer on this device.",
        0x05|0x2f|0x3a=>"The security key timed out.",
        0x27|0x2d=>"The security key declined the request.",
        _=>"Cannot access this security key. Check the connection, device permissions and FIDO2 support.",
    };
    Err(err.into())
}

fn pin_bytes(mut pin: Pin) -> Result<Pin> {
    if !(4..=63).contains(&pin.len()) || pin.contains(&0) {
        return Err("Enter the security key’s PIN (4–63 bytes).".into());
    }
    pin.push(0);
    Ok(pin)
}

unsafe fn display(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: caller keeps the owner of this NUL-terminated string alive.
    unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect()
}

pub fn discover() -> Result<Vec<Key>> {
    // SAFETY: per-thread libfido2 initialization, bounded indexing, and all
    // borrowed native strings copied before the info array is freed.
    unsafe {
        fido_init(0);
        let set = Owned::new(fido_dev_info_new(MAX_KEYS), free_info)?;
        let mut count = 0;
        message(fido_dev_info_manifest(set.ptr(), MAX_KEYS, &mut count))?;
        let mut keys = Vec::new();
        for i in 0..count.min(MAX_KEYS) {
            let info = fido_dev_info_ptr(set.ptr(), i);
            if info.is_null() {
                continue;
            }
            let path = fido_dev_info_path(info);
            if path.is_null() {
                continue;
            }
            let product = display(fido_dev_info_product_string(info));
            let name = if product.trim().is_empty() {
                "Security key"
            } else {
                &product
            };
            keys.push(Key {
                name: format!("{} · {}", i + 1, name),
                path: CStr::from_ptr(path).to_owned(),
            });
        }
        Ok(keys)
    }
}

fn with_device<T>(
    key: &Key,
    pin: Pin,
    action: impl FnOnce(*mut Dev, *const c_char) -> Result<T>,
) -> Result<T> {
    let pin = pin_bytes(pin)?;
    // SAFETY: the device and the terminated PIN live through the synchronous
    // action. No pointers escape these private operations.
    unsafe {
        fido_init(0);
        let dev = Owned::new(fido_dev_new(), fido_dev_free)?;
        let p = dev.ptr();
        message(fido_dev_set_timeout(p, 15_000))?;
        message(fido_dev_open(p, key.path.as_ptr()))?;
        let mut retries = 0;
        let result = if !fido_dev_supports_credman(p) {
            Err("This key does not support FIDO2 passkey management.".into())
        } else if !fido_dev_has_pin(p) {
            Err("Set up a PIN using the security key’s management utility first.".into())
        } else if fido_dev_get_retry_count(p, &mut retries) == 0 && retries <= 1 {
            Err(
                "The key has at most one PIN attempt left. Use its management utility to continue."
                    .into(),
            )
        } else {
            action(p, pin.as_ptr().cast())
        };
        fido_dev_close(p);
        result
    }
}

pub fn list(key: &Key, pin: Pin) -> Result<Vec<Account>> {
    with_device(key, pin, |dev, pin| {
        // SAFETY: the RP and credential lists own their respective borrowed
        // pointers. Counts come from libfido2, and we copy each ID before drop.
        unsafe {
            let rps = Owned::new(fido_credman_rp_new(), fido_credman_rp_free)?;
            let result = fido_credman_get_dev_rp(dev, rps.ptr(), pin);
            if result == 0x2e {
                return Ok(vec![]);
            }
            message(result)?;
            let mut accounts = Vec::new();
            for i in 0..fido_credman_rp_count(rps.ptr()) {
                let rp = fido_credman_rp_id(rps.ptr(), i);
                if rp.is_null() {
                    continue;
                }
                let rks = Owned::new(fido_credman_rk_new(), fido_credman_rk_free)?;
                message(fido_credman_get_dev_rk(dev, rp, rks.ptr(), pin))?;
                for j in 0..fido_credman_rk_count(rks.ptr()) {
                    let cred = fido_credman_rk(rks.ptr(), j);
                    if cred.is_null() {
                        continue;
                    }
                    let data = fido_cred_id_ptr(cred);
                    let len = fido_cred_id_len(cred);
                    if data.is_null() || !(1..=65535).contains(&len) {
                        continue;
                    }
                    let mut user = display(fido_cred_user_name(cred));
                    if user.is_empty() {
                        user = display(fido_cred_display_name(cred));
                    }
                    if user.is_empty() {
                        user = "Unnamed account".into();
                    }
                    accounts.push(Account {
                        site: display(rp),
                        user,
                        id: std::slice::from_raw_parts(data, len).to_vec(),
                    });
                }
            }
            Ok(accounts)
        }
    })
}

pub fn delete(key: &Key, account: &Account, pin: Pin) -> Result<()> {
    // SAFETY: the identifier is owned by the selected Account, copied from
    // the credential-management response. Its slice lives through this call.
    with_device(key, pin, |dev, pin| unsafe {
        message(fido_credman_del_dev_rk(
            dev,
            account.id.as_ptr(),
            account.id.len(),
            pin,
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_validation_is_local_and_does_not_touch_hardware() {
        for value in [vec![], vec![b'1'; 3], vec![b'1'; 64], vec![0; 4]] {
            assert!(pin_bytes(Pin::new(value)).is_err());
        }
        let valid = pin_bytes(Pin::new(vec![b'a'; 4])).unwrap();
        assert_eq!(valid.last(), Some(&0));
        assert!(message(0x31).unwrap_err().contains("Incorrect PIN"));
        assert!(message(0x32).unwrap_err().contains("blocked"));
    }
}
