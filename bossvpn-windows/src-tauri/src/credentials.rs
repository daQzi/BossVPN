use anyhow::Result;

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn target_name(service: &str, account: &str) -> Vec<u16> {
        to_wide(&format!("BossVPN:{service}:{account}"))
    }

    pub fn read(service: &str, account: &str) -> Option<String> {
        let target = target_name(service, account);
        let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) == 0 || ptr.is_null() {
                return None;
            }
            let cred = &*ptr;
            let bytes =
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
            let result = String::from_utf8(bytes.to_vec()).ok();
            CredFree(ptr as *const _);
            result
        }
    }

    pub fn save(service: &str, account: &str, password: &str) -> Result<()> {
        let mut target = target_name(service, account);
        let mut user = to_wide(account);
        let blob = password.as_bytes();
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: unsafe { std::mem::zeroed() },
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_ptr() as *mut u8,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: user.as_mut_ptr(),
        };
        let ok = unsafe { CredWriteW(&cred, 0) };
        if ok == 0 {
            anyhow::bail!("写入 Windows 凭据管理器失败");
        }
        Ok(())
    }

    #[allow(dead_code)]
    pub fn delete(service: &str, account: &str) {
        let target = target_name(service, account);
        unsafe {
            let _ = CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::*;
    use std::process::Command;

    pub fn read(service: &str, account: &str) -> Option<String> {
        let out = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", service, "-a", account, "-w"])
            .output()
            .ok()?;
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout)
                .trim_end_matches(&['\r', '\n'][..])
                .to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }

    pub fn save(service: &str, account: &str, password: &str) -> Result<()> {
        let hex: String = password.bytes().map(|b| format!("{b:02x}")).collect();
        let status = Command::new("/usr/bin/security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                service,
                "-a",
                account,
                "-X",
                &hex,
            ])
            .status()?;
        if !status.success() {
            anyhow::bail!("保存密码到系统钥匙串失败");
        }
        Ok(())
    }

    #[allow(dead_code)]
    pub fn delete(service: &str, account: &str) {
        let _ = Command::new("/usr/bin/security")
            .args(["delete-generic-password", "-s", service, "-a", account])
            .status();
    }
}

pub fn account_name(profile_id: &str, username: &str) -> String {
    format!("{profile_id}:{username}")
}

pub fn read_password(service: &str, account: &str) -> Option<String> {
    platform::read(service, account)
}

pub fn save_password(service: &str, account: &str, password: &str) -> Result<()> {
    platform::save(service, account, password)
}
