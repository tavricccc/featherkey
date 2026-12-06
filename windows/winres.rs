//! VERSIONINFO resource encoding adapted from Nanako Tsai's BopoMola #189.
//! https://github.com/Nanako0129/BopoMola/pull/189

const LANGUAGE_ID: u16 = 0x0404; // zh-TW
const UNICODE_CODE_PAGE: u16 = 1200;

pub struct VersionInfo<'a> {
    pub version: (u16, u16, u16),
    pub version_str: &'a str,
    pub is_dll: bool,
    pub product_name: &'a str,
    pub file_description: &'a str,
    pub internal_name: &'a str,
    pub legal_copyright: &'a str,
    pub original_filename: &'a str,
    pub prerelease: bool,
}

fn push_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn pad4(buf: &mut Vec<u8>) {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

fn push_wstr_nul(buf: &mut Vec<u8>, s: &str) {
    assert!(!s.contains('\0'), "VERSIONINFO string must not contain NUL");
    for unit in s.encode_utf16() {
        push_u16(buf, unit);
    }
    push_u16(buf, 0);
}

fn patch_len(buf: &mut [u8]) {
    let len = u16::try_from(buf.len()).expect("VERSIONINFO block exceeds u16::MAX");
    buf[0..2].copy_from_slice(&len.to_le_bytes());
}

fn build_string_entry(key: &str, val: &str) -> Vec<u8> {
    assert!(!key.contains('\0') && !val.contains('\0'), "VERSIONINFO string must not contain NUL");
    let val_wchars = u16::try_from(val.encode_utf16().count() + 1).expect("VERSIONINFO value length exceeds u16::MAX");
    let mut out = Vec::new();
    push_u16(&mut out, 0); // wLength (patched below)
    push_u16(&mut out, val_wchars); // wValueLength (in WCHARs including NUL)
    push_u16(&mut out, 1); // wType = 1 (text)
    push_wstr_nul(&mut out, key);
    pad4(&mut out);
    push_wstr_nul(&mut out, val);
    patch_len(&mut out);
    out
}

fn build_string_table(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 0); // wLength
    push_u16(&mut out, 0); // wValueLength
    push_u16(&mut out, 1); // wType = 1 (text)
    push_wstr_nul(&mut out, &format!("{LANGUAGE_ID:04X}{UNICODE_CODE_PAGE:04X}"));
    pad4(&mut out);
    for (k, v) in entries {
        pad4(&mut out);
        out.extend_from_slice(&build_string_entry(k, v));
    }
    patch_len(&mut out);
    out
}

fn build_string_file_info(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 0); // wLength
    push_u16(&mut out, 0); // wValueLength
    push_u16(&mut out, 1); // wType = 1 (text)
    push_wstr_nul(&mut out, "StringFileInfo");
    pad4(&mut out);
    out.extend_from_slice(&build_string_table(entries));
    patch_len(&mut out);
    out
}

fn build_var_file_info() -> Vec<u8> {
    let mut var = Vec::new();
    push_u16(&mut var, 0); // wLength
    push_u16(&mut var, 4); // wValueLength = 4 bytes (binary)
    push_u16(&mut var, 0); // wType = 0 (binary)
    push_wstr_nul(&mut var, "Translation");
    pad4(&mut var);
    push_u16(&mut var, LANGUAGE_ID);
    push_u16(&mut var, UNICODE_CODE_PAGE);
    patch_len(&mut var);

    let mut out = Vec::new();
    push_u16(&mut out, 0); // wLength
    push_u16(&mut out, 0); // wValueLength
    push_u16(&mut out, 1); // wType = 1 (text)
    push_wstr_nul(&mut out, "VarFileInfo");
    pad4(&mut out);
    out.extend_from_slice(&var);
    patch_len(&mut out);
    out
}

/// Builds a complete 32-bit Windows `.res` file containing one `RT_VERSION` (ID 1) `VS_VERSION_INFO` resource.
pub fn build_version_res(info: &VersionInfo<'_>) -> Vec<u8> {
    let (major, minor, patch) = info.version;
    let ver_ms = (u32::from(major) << 16) | u32::from(minor);
    let ver_ls = u32::from(patch) << 16;
    let file_type = if info.is_dll { 0x0000_0002u32 } else { 0x0000_0001u32 };

    let entries = [
        ("FileDescription", info.file_description),
        ("FileVersion", info.version_str),
        ("InternalName", info.internal_name),
        ("LegalCopyright", info.legal_copyright),
        ("OriginalFilename", info.original_filename),
        ("ProductName", info.product_name),
        ("ProductVersion", info.version_str),
    ];

    let mut vs = Vec::new();
    push_u16(&mut vs, 0); // wLength
    push_u16(&mut vs, 52); // wValueLength = sizeof(VS_FIXEDFILEINFO)
    push_u16(&mut vs, 0); // wType = 0 (binary)
    push_wstr_nul(&mut vs, "VS_VERSION_INFO");
    pad4(&mut vs);

    // VS_FIXEDFILEINFO (52 bytes)
    push_u32(&mut vs, 0xFEEF_04BD); // dwSignature
    push_u32(&mut vs, 0x0001_0000); // dwStrucVersion
    push_u32(&mut vs, ver_ms); // dwFileVersionMS
    push_u32(&mut vs, ver_ls); // dwFileVersionLS
    push_u32(&mut vs, ver_ms); // dwProductVersionMS
    push_u32(&mut vs, ver_ls); // dwProductVersionLS
    push_u32(&mut vs, 0x0000_003F); // dwFileFlagsMask (VS_FFI_FILEFLAGSMASK)
    push_u32(&mut vs, if info.prerelease { 0x0000_0002 } else { 0 }); // VS_FF_PRERELEASE
    push_u32(&mut vs, 0x0004_0004); // dwFileOS (VOS_NT_WINDOWS32)
    push_u32(&mut vs, file_type); // dwFileType (VFT_APP / VFT_DLL)
    push_u32(&mut vs, 0); // dwFileSubtype
    push_u32(&mut vs, 0); // dwFileDateMS
    push_u32(&mut vs, 0); // dwFileDateLS

    pad4(&mut vs);
    vs.extend_from_slice(&build_string_file_info(&entries));
    pad4(&mut vs);
    vs.extend_from_slice(&build_var_file_info());
    patch_len(&mut vs);

    let mut res = Vec::with_capacity(64 + vs.len() + 4);
    // 1. Mandatory 32-byte 32-bit .res format marker header (DataSize = 0, HeaderSize = 32).
    push_u32(&mut res, 0); // DataSize
    push_u32(&mut res, 32); // HeaderSize
    push_u16(&mut res, 0xFFFF); // Type ordinal marker
    push_u16(&mut res, 0); // Type = 0
    push_u16(&mut res, 0xFFFF); // Name ordinal marker
    push_u16(&mut res, 0); // Name = 0
    push_u32(&mut res, 0); // DataVersion
    push_u16(&mut res, 0); // MemoryFlags
    push_u16(&mut res, 0); // LanguageId
    push_u32(&mut res, 0); // Version
    push_u32(&mut res, 0); // Characteristics

    // 2. RT_VERSION (16), ID 1 (VS_VERSION_INFO).
    push_u32(&mut res, u32::try_from(vs.len()).expect("VS_VERSION_INFO exceeds u32::MAX"));
    push_u32(&mut res, 32); // HeaderSize
    push_u16(&mut res, 0xFFFF); // Type ordinal marker
    push_u16(&mut res, 16); // RT_VERSION
    push_u16(&mut res, 0xFFFF); // Name ordinal marker
    push_u16(&mut res, 1); // VS_VERSION_INFO
    push_u32(&mut res, 0); // DataVersion
    push_u16(&mut res, 0x0030); // MOVEABLE | PURE
    push_u16(&mut res, LANGUAGE_ID);
    push_u32(&mut res, 0); // Version
    push_u32(&mut res, 0); // Characteristics

    res.extend_from_slice(&vs);
    pad4(&mut res);
    res
}
