use std::path::Path;

pub fn validate_secret_id(secret_id: &str) -> Result<(), String> {
    if secret_id.len() < 4 || secret_id.len() > 64 {
        return Err("密钥标识长度须为 4–64 位".into());
    }
    if !secret_id
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        return Err("密钥标识仅允许字母、数字、下划线或短横线".into());
    }
    Ok(())
}

pub fn validate_secret_value(secret: &str) -> Result<(), String> {
    if secret.is_empty()
        || secret.len() > 8192
        || !secret
            .bytes()
            .all(|c| c.is_ascii_graphic() && c != b'"' && c != b'\\')
    {
        return Err("API 密钥为空或包含无效字符（不允许空格、引号或反斜杠）".into());
    }
    Ok(())
}

pub fn save_secret(data_dir: &Path, secret_id: &str, secret: &str) -> Result<(), String> {
    validate_secret_id(secret_id)?;
    validate_secret_value(secret)?;
    platform::save_secret(data_dir, secret_id, secret)
}

pub fn load_secret(data_dir: &Path, secret_id: &str) -> Result<String, String> {
    validate_secret_id(secret_id)?;
    let secret = platform::load_secret(data_dir, secret_id)?;
    validate_secret_value(&secret)?;
    Ok(secret)
}

pub fn has_secret(data_dir: &Path, secret_id: &str) -> Result<bool, String> {
    validate_secret_id(secret_id)?;
    platform::has_secret(data_dir, secret_id)
}

pub fn delete_secret(data_dir: &Path, secret_id: &str) -> Result<(), String> {
    validate_secret_id(secret_id)?;
    platform::delete_secret(data_dir, secret_id)
}

pub fn load_local_bot_token(data_dir: &Path, secret_id: &str) -> Result<String, String> {
    if !secret_id.starts_with("local_tok_") {
        return Err("仅允许读取本地 agent-bot 令牌".into());
    }
    load_secret(data_dir, secret_id)
}

const SYNC_PASSPHRASE_SECRET_ID: &str = "mayflower_sync_e2ee_v1";

pub fn validate_passphrase(passphrase: &str) -> Result<(), String> {
    if passphrase.len() < 8 || passphrase.len() > 256 {
        return Err("同步加密口令长度须为 8–256 字节".into());
    }
    if passphrase.chars().any(|c| c.is_control()) {
        return Err("同步加密口令不允许包含控制字符或换行符".into());
    }
    Ok(())
}

pub fn save_sync_passphrase(data_dir: &Path, passphrase: &str) -> Result<(), String> {
    validate_passphrase(passphrase)?;
    platform::save_secret(data_dir, SYNC_PASSPHRASE_SECRET_ID, passphrase)
}

pub fn load_sync_passphrase(data_dir: &Path) -> Result<String, String> {
    let pass = platform::load_secret(data_dir, SYNC_PASSPHRASE_SECRET_ID)?;
    validate_passphrase(&pass)?;
    Ok(pass)
}

pub fn has_sync_passphrase(data_dir: &Path) -> Result<bool, String> {
    platform::has_secret(data_dir, SYNC_PASSPHRASE_SECRET_ID)
}

pub fn delete_sync_passphrase(data_dir: &Path) -> Result<(), String> {
    platform::delete_secret(data_dir, SYNC_PASSPHRASE_SECRET_ID)
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};

    #[repr(C)]
    struct CryptDataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const CryptDataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const CryptDataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut CryptDataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const CryptDataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const CryptDataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut CryptDataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    fn secret_path(data_dir: &Path, secret_id: &str) -> PathBuf {
        data_dir.join("secrets").join(format!("{secret_id}.dpapi"))
    }

    fn entropy_bytes(secret_id: &str) -> Vec<u8> {
        format!("mayflower.api_secret.v1:{secret_id}").into_bytes()
    }

    fn dpapi_protect(plain: &[u8], secret_id: &str) -> Result<Vec<u8>, String> {
        let mut plain_buf = plain.to_vec();
        let mut entropy = entropy_bytes(secret_id);
        let in_blob = CryptDataBlob {
            cb_data: u32::try_from(plain_buf.len()).map_err(|_| "密钥长度超出限制")?,
            pb_data: plain_buf.as_mut_ptr(),
        };
        let entropy_blob = CryptDataBlob {
            cb_data: u32::try_from(entropy.len()).map_err(|_| "熵长度超出限制")?,
            pb_data: entropy.as_mut_ptr(),
        };
        let mut out_blob = CryptDataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                std::ptr::null(),
                &entropy_blob,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        plain_buf.fill(0);
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err("Windows DPAPI 加密保存密钥失败".into());
        }
        let cipher = unsafe {
            let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize);
            let vec = slice.to_vec();
            LocalFree(out_blob.pb_data.cast::<c_void>());
            vec
        };
        Ok(cipher)
    }

    fn dpapi_unprotect(cipher: &[u8], secret_id: &str) -> Result<Vec<u8>, String> {
        let mut cipher_buf = cipher.to_vec();
        let mut entropy = entropy_bytes(secret_id);
        let in_blob = CryptDataBlob {
            cb_data: u32::try_from(cipher_buf.len()).map_err(|_| "密文长度超出限制")?,
            pb_data: cipher_buf.as_mut_ptr(),
        };
        let entropy_blob = CryptDataBlob {
            cb_data: u32::try_from(entropy.len()).map_err(|_| "熵长度超出限制")?,
            pb_data: entropy.as_mut_ptr(),
        };
        let mut out_blob = CryptDataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                std::ptr::null_mut(),
                &entropy_blob,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err("无法解密已保存的 API 密钥，请重新输入并保存".into());
        }
        let plain = unsafe {
            let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize);
            let vec = slice.to_vec();
            std::ptr::write_bytes(out_blob.pb_data, 0, out_blob.cb_data as usize);
            LocalFree(out_blob.pb_data.cast::<c_void>());
            vec
        };
        Ok(plain)
    }

    pub fn save_secret(data_dir: &Path, secret_id: &str, secret: &str) -> Result<(), String> {
        let dir = data_dir.join("secrets");
        std::fs::create_dir_all(&dir).map_err(|_| "无法创建本机密钥存储目录")?;
        let cipher = dpapi_protect(secret.as_bytes(), secret_id)?;
        let target = secret_path(data_dir, secret_id);
        let tmp = dir.join(format!(".{secret_id}.{}.tmp", std::process::id()));
        std::fs::write(&tmp, &cipher).map_err(|_| "无法写入加密密钥文件")?;
        if let Err(err) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("保存加密密钥文件失败: {err}"));
        }
        Ok(())
    }

    pub fn load_secret(data_dir: &Path, secret_id: &str) -> Result<String, String> {
        let path = secret_path(data_dir, secret_id);
        let cipher =
            std::fs::read(&path).map_err(|_| "未找到已保存的 API 密钥，请在 Bot 设置中输入密钥")?;
        let mut plain = dpapi_unprotect(&cipher, secret_id)?;
        let out = String::from_utf8(plain.clone())
            .map_err(|_| "已保存的 API 密钥编码无效，请重新保存".to_string());
        plain.fill(0);
        out
    }

    pub fn has_secret(data_dir: &Path, secret_id: &str) -> Result<bool, String> {
        Ok(secret_path(data_dir, secret_id).is_file())
    }

    pub fn delete_secret(data_dir: &Path, secret_id: &str) -> Result<(), String> {
        let path = secret_path(data_dir, secret_id);
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("删除已保存的 API 密钥失败".into()),
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Stdio};

    const SERVICE: &str = "com.mayflower.workbench.api";
    const HEX_PREFIX: &str = "mfhex:";

    fn encode_hex(raw: &[u8]) -> String {
        let mut out = String::with_capacity(HEX_PREFIX.len() + raw.len() * 2);
        out.push_str(HEX_PREFIX);
        for b in raw {
            out.push_str(&format!("{b:02x}"));
        }
        out
    }

    fn decode_value(raw: &str) -> Result<String, String> {
        let trimmed = raw.trim();
        let Some(hex) = trimmed.strip_prefix(HEX_PREFIX) else {
            return Ok(trimmed.to_owned());
        };
        if hex.len() % 2 != 0 {
            return Err("Keychain 密钥格式无效".into());
        }
        let mut bytes = Vec::with_capacity(hex.len() / 2);
        for chunk in hex.as_bytes().chunks_exact(2) {
            let s = std::str::from_utf8(chunk).map_err(|_| "Keychain 密钥编码无效")?;
            let b = u8::from_str_radix(s, 16).map_err(|_| "Keychain 密钥编码无效")?;
            bytes.push(b);
        }
        String::from_utf8(bytes).map_err(|_| "Keychain 密钥编码无效".into())
    }

    pub fn save_secret(_data_dir: &Path, secret_id: &str, secret: &str) -> Result<(), String> {
        // Pass the secret via `security -i` stdin so it never appears in process arguments.
        let mut child = Command::new("/usr/bin/security")
            .arg("-i")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "无法调用 macOS Keychain (security)")?;
        let encoded = encode_hex(secret.as_bytes());
        let line = format!("add-generic-password -U -a {secret_id} -s {SERVICE} -w {encoded}\n");
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(line.as_bytes())
                .map_err(|_| "无法写入 macOS Keychain")?;
        }
        let status = child.wait().map_err(|_| "macOS Keychain 保存异常")?;
        if !status.success() {
            return Err("macOS Keychain 保存密钥失败".into());
        }
        Ok(())
    }

    pub fn load_secret(_data_dir: &Path, secret_id: &str) -> Result<String, String> {
        let output = Command::new("/usr/bin/security")
            .args([
                "find-generic-password",
                "-a",
                secret_id,
                "-s",
                SERVICE,
                "-w",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|_| "无法读取 macOS Keychain")?;
        if !output.status.success() {
            return Err(
                "未在 macOS Keychain 找到已保存的 API 密钥，请在 Bot 设置中输入密钥".into(),
            );
        }
        let raw = String::from_utf8(output.stdout).map_err(|_| "Keychain 密钥编码无效")?;
        decode_value(&raw)
    }

    pub fn has_secret(_data_dir: &Path, secret_id: &str) -> Result<bool, String> {
        let status = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-a", secret_id, "-s", SERVICE])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| "无法查询 macOS Keychain")?;
        Ok(status.success())
    }

    pub fn delete_secret(_data_dir: &Path, secret_id: &str) -> Result<(), String> {
        let status = Command::new("/usr/bin/security")
            .args(["delete-generic-password", "-a", secret_id, "-s", SERVICE])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| "无法删除 macOS Keychain 密钥")?;
        let _ = status;
        Ok(())
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use std::path::Path;

    pub fn save_secret(_data_dir: &Path, _secret_id: &str, _secret: &str) -> Result<(), String> {
        Err("当前系统暂不支持内置加密保存密钥，请改用环境变量模式".into())
    }

    pub fn load_secret(_data_dir: &Path, _secret_id: &str) -> Result<String, String> {
        Err("当前系统暂不支持内置加密保存密钥，请改用环境变量模式".into())
    }

    pub fn has_secret(_data_dir: &Path, _secret_id: &str) -> Result<bool, String> {
        Ok(false)
    }

    pub fn delete_secret(_data_dir: &Path, _secret_id: &str) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_secret_ids_and_values() {
        assert!(validate_secret_id("sec_bot_1234").is_ok());
        for bad in ["", "abc", "../escape", "bad/id", "bad space", "bad.id"] {
            assert!(validate_secret_id(bad).is_err(), "should reject {bad}");
        }
        assert!(validate_secret_value("sk-test-123456").is_ok());
        for bad in ["", "has space", "has\"quote", "has\\slash", "中文"] {
            assert!(validate_secret_value(bad).is_err(), "should reject {bad}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_round_trip_overwrite_tamper_and_delete() {
        let dir =
            std::env::temp_dir().join(format!("mayflower_secrets_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sid = "sec_test_roundtrip";

        assert!(!has_secret(&dir, sid).unwrap());
        save_secret(&dir, sid, "sk-example-first-0001").unwrap();
        assert!(has_secret(&dir, sid).unwrap());
        assert_eq!(load_secret(&dir, sid).unwrap(), "sk-example-first-0001");

        // Ensure ciphertext on disk does not contain plaintext.
        let path = dir.join("secrets").join(format!("{sid}.dpapi"));
        let disk = std::fs::read(&path).unwrap();
        assert!(!disk.windows(10).any(|w| w == b"sk-example"));

        // Overwrite works cleanly.
        save_secret(&dir, sid, "sk-example-second-0002").unwrap();
        assert_eq!(load_secret(&dir, sid).unwrap(), "sk-example-second-0002");

        // Wrong secret_id fails due to bound entropy.
        let copy_id = "sec_test_wrong_entropy";
        std::fs::copy(&path, dir.join("secrets").join(format!("{copy_id}.dpapi"))).unwrap();
        assert!(load_secret(&dir, copy_id).is_err());

        // Tampered ciphertext fails.
        let mut tampered = disk.clone();
        if let Some(last) = tampered.last_mut() {
            *last ^= 0xFF;
        }
        std::fs::write(&path, tampered).unwrap();
        assert!(load_secret(&dir, sid).is_err());

        delete_secret(&dir, sid).unwrap();
        delete_secret(&dir, copy_id).unwrap();
        assert!(!has_secret(&dir, sid).unwrap());

        // Namespace isolation: local_bot_token reader must reject external API secret IDs.
        save_secret(&dir, "sec_external_1", "sk-external-secret").unwrap();
        assert!(load_local_bot_token(&dir, "sec_external_1").is_err());
        save_secret(&dir, "local_tok_bot_1", "desktop_token_abc").unwrap();
        assert_eq!(
            load_local_bot_token(&dir, "local_tok_bot_1").unwrap(),
            "desktop_token_abc"
        );
        delete_secret(&dir, "sec_external_1").unwrap();
        delete_secret(&dir, "local_tok_bot_1").unwrap();

        // Sync E2EE passphrase supports spaces and isolates from general API secrets.
        assert!(!has_sync_passphrase(&dir).unwrap());
        assert!(validate_passphrase("short").is_err());
        assert!(validate_passphrase("has\nnewline123").is_err());
        save_sync_passphrase(&dir, "correct horse battery staple").unwrap();
        assert!(has_sync_passphrase(&dir).unwrap());
        assert_eq!(
            load_sync_passphrase(&dir).unwrap(),
            "correct horse battery staple"
        );
        delete_sync_passphrase(&dir).unwrap();
        assert!(!has_sync_passphrase(&dir).unwrap());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
