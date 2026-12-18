// Generic credentials are isolated to the current Windows user on this machine.
// The target does not depend on the executable path or release version.
use windows_sys::Win32::Security::Credentials::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn save(name: &str, mut data: Vec<u8>) -> bool {
    let mut target = wide(name);
    let mut user = wide("Sputnik");
    let entry = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: target.as_mut_ptr(),
        UserName: user.as_mut_ptr(),
        CredentialBlob: data.as_mut_ptr(),
        CredentialBlobSize: data.len() as u32,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // All buffers outlive this synchronous call.
    unsafe { CredWriteW(&entry, 0) != 0 }
}

pub fn load(name: &str) -> Option<Vec<u8>> {
    let mut ptr = std::ptr::null_mut();
    // CredReadW owns all nested buffers until CredFree. Copy before freeing.
    unsafe {
        if CredReadW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
            return None;
        }
        let entry = ptr.as_ref()?;
        let data = (!entry.CredentialBlob.is_null()).then(|| {
            std::slice::from_raw_parts(entry.CredentialBlob, entry.CredentialBlobSize as usize)
                .to_vec()
        });
        CredFree(ptr.cast());
        data
    }
}

pub fn delete(name: &str) {
    unsafe {
        CredDeleteW(wide(name).as_ptr(), CRED_TYPE_GENERIC, 0);
    }
}
