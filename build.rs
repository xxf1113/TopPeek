//! Attaches the application resources to the executable: the icon
//! (`assets/app.ico`), a `VERSIONINFO` block and an application manifest
//! (`RT_MANIFEST`) that turns on ComCtl32 v6 (modern Win11 control visuals) plus
//! `PerMonitorV2` DPI awareness, so Explorer, Task Manager and the file
//! properties all show the program as "TopPeek".
//!
//! rustc cannot attach PE resources on its own and the project keeps a
//! dependency-free build, so this script converts them itself:
//!
//! * MSVC targets: `link.exe` consumes compiled `.res` files directly.
//! * GNU targets: `ld` needs a COFF object with a `.rsrc` section instead. That
//!   is normally what `windres` produces, but rustup's MinGW toolchain ships
//!   without it, so the object is assembled here. The layout mirrors a
//!   windres object: directory offsets stay section-relative while each
//!   `IMAGE_RESOURCE_DATA_ENTRY.OffsetToData` is an RVA expressed as an
//!   `IMAGE_REL_AMD64_ADDR32NB` relocation against the section symbol.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const RT_MANIFEST: u16 = 24;
const LANG_EN_US: u16 = 0x0409;

struct Frame {
    width: u8, // 0 encodes 256 px, exactly like an ICONDIRENTRY
    height: u8,
    planes: u16,
    bit_count: u16,
    data: Vec<u8>,
}

/// One resource: `(type id, resource id, payload)`, language is always en-US.
type Resource = (u16, u16, Vec<u8>);

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico = fs::read("assets/app.ico").expect("assets/app.ico should be readable");
    let frames = parse_ico(&ico).expect("assets/app.ico should contain at least one frame");

    let mut resources: Vec<Resource> = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        resources.push((RT_ICON, index as u16 + 1, frame.data.clone()));
    }
    resources.push((RT_GROUP_ICON, 1, group_icon(&frames)));
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_default();
    resources.push((RT_VERSION, 1, version_info(&version)));
    resources.push((RT_MANIFEST, 1, manifest_xml(&version).into_bytes()));
    resources.sort_by_key(|(type_id, id, _)| (*type_id, *id));

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let (name, bytes) = match (target_env.as_str(), target_arch.as_str()) {
        ("msvc", _) => ("app.res", build_res(&resources)),
        ("gnu", "x86_64") => ("app_rsrc.o", build_coff_rsrc(&resources)),
        _ => return,
    };

    let dir = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR for build scripts"));
    let path = dir.join(name);
    fs::write(&path, bytes).expect("failed to write the generated resource input");
    println!("cargo:rustc-link-arg={}", path.display());
}

fn parse_version_quad(version: &str) -> (u16, u16, u16, u16) {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = core.split('.').map(|part| {
        part.bytes()
            .take_while(u8::is_ascii_digit)
            .fold(0u16, |acc, d| {
                acc.saturating_mul(10).saturating_add(u16::from(d - b'0'))
            })
    });
    let mut next = || parts.next().unwrap_or(0);
    (next(), next(), next(), next())
}

/// Application manifest: ComCtl32 v6（Win11 现代控件视觉样式）+ `PerMonitorV2` DPI 感知
/// + Win10/11 兼容性 ID。MSVC（`.res`）与 GNU（`.o`）两条路径都把它当普通资源带上。
fn manifest_xml(version: &str) -> String {
    let (maj, min, pat, bld) = parse_version_quad(version);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="TopPeek" version="{maj}.{min}.{pat}.{bld}" processorArchitecture="*" />
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*" />
    </dependentAssembly>
  </dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}" />
    </application>
  </compatibility>
</assembly>
"#
    )
}

fn parse_ico(ico: &[u8]) -> Option<Vec<Frame>> {
    let header = ico.get(..6)?;
    if u16::from_le_bytes([header[0], header[1]]) != 0
        || u16::from_le_bytes([header[2], header[3]]) != 1
    {
        return None;
    }
    let count = usize::from(u16::from_le_bytes([header[4], header[5]]));
    if count == 0 {
        return None;
    }
    let mut frames = Vec::with_capacity(count);
    for i in 0..count {
        let entry = ico.get(6 + 16 * i..6 + 16 * (i + 1))?;
        let size = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
        let end = offset.checked_add(size)?;
        let data = ico.get(offset..end)?.to_vec();
        frames.push(Frame {
            width: entry[0],
            height: entry[1],
            planes: u16::from_le_bytes([entry[4], entry[5]]),
            bit_count: u16::from_le_bytes([entry[6], entry[7]]),
            data,
        });
    }
    Some(frames)
}

/// `GRPICONDIR`: the icon group that points at the individual `RT_ICON` images.
fn group_icon(frames: &[Frame]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + 14 * frames.len());
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type: icon
    out.extend_from_slice(&(frames.len() as u16).to_le_bytes());
    for (index, frame) in frames.iter().enumerate() {
        out.push(frame.width);
        out.push(frame.height);
        out.push(0); // colour count
        out.push(0); // reserved
        out.extend_from_slice(&frame.planes.max(1).to_le_bytes());
        out.extend_from_slice(&frame.bit_count.max(32).to_le_bytes());
        out.extend_from_slice(&(frame.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(index as u16 + 1).to_le_bytes());
    }
    out
}

fn align4(value: usize) -> usize {
    (value + 3) & !3
}

fn pad4(buf: &mut Vec<u8>) {
    while !buf.len().is_multiple_of(4) {
        buf.push(0);
    }
}

fn put_u16(buf: &mut [u8], offset: usize, value: u16) {
    buf[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(buf: &mut [u8], offset: usize, value: u32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// A `VS_VERSIONINFO`-style node: 6-byte header, key, value, children; all
/// variable-length parts DWORD aligned. `value_len` is in bytes for binary
/// values and in UTF-16 code units (including the terminator) for text.
fn version_block(
    key: &str,
    value_len: u16,
    value_type: u16,
    value: &[u8],
    children: &[Vec<u8>],
) -> Vec<u8> {
    let mut out = vec![0u8; 6];
    out.extend_from_slice(&wide(key));
    pad4(&mut out);
    out.extend_from_slice(value);
    pad4(&mut out);
    for child in children {
        out.extend_from_slice(child);
        pad4(&mut out);
    }
    let length = out.len() as u16;
    put_u16(&mut out, 0, length); // wLength
    put_u16(&mut out, 2, value_len); // wValueLength
    put_u16(&mut out, 4, value_type); // wType
    out
}

fn version_string(key: &str, value: &str) -> Vec<u8> {
    let value = wide(value);
    // For text values wValueLength counts UTF-16 code units including the terminator.
    version_block(key, (value.len() / 2) as u16, 1, &value, &[])
}

fn fixed_file_info(version: &str) -> Vec<u8> {
    let (major, minor, patch, build) = parse_version_quad(version);
    let high = u32::from(major) << 16 | u32::from(minor);
    let low = u32::from(patch) << 16 | u32::from(build);
    let fields: [u32; 13] = [
        0xFEEF_04BD, // signature
        0x0001_0000, // struct version
        high,        // file version MS
        low,         // file version LS
        high,        // product version MS
        low,         // product version LS
        0x3F,        // flags mask
        0,           // flags
        0x0004_0004, // VOS_NT_WINDOWS32
        1,           // VFT_APP
        0,           // subtype
        0,           // file date MS
        0,           // file date LS
    ];
    fields
        .iter()
        .flat_map(|field| field.to_le_bytes())
        .collect()
}

/// `VERSIONINFO` payload shown by Explorer's Details pane and Task Manager.
fn version_info(version: &str) -> Vec<u8> {
    let strings = [
        ("FileDescription", "TopPeek"),
        ("FileVersion", version),
        ("InternalName", "TopPeek"),
        ("OriginalFilename", "TopPeek.exe"),
        ("ProductName", "TopPeek"),
        ("ProductVersion", version),
    ];
    let table_children: Vec<Vec<u8>> = strings
        .iter()
        .map(|(key, value)| version_string(key, value))
        .collect();
    let string_table = version_block("040904b0", 0, 1, &[], &table_children);
    let string_file_info = version_block("StringFileInfo", 0, 1, &[], &[string_table]);
    let translation: Vec<u8> = [0x0409u16, 1200u16]
        .iter()
        .flat_map(|word| word.to_le_bytes())
        .collect();
    let var = version_block(
        "Translation",
        translation.len() as u16,
        0,
        &translation,
        &[],
    );
    let var_file_info = version_block("VarFileInfo", 0, 1, &[], &[var]);
    version_block(
        "VS_VERSION_INFO",
        52,
        0,
        &fixed_file_info(version),
        &[string_file_info, var_file_info],
    )
}

/// Compiled `.res` file consumed by `link.exe` on MSVC targets.
///
/// The layout is what Microsoft's `rc.exe` emits; link.exe (CVTRES) rejects the
/// file with LNK1136 without all three of these details:
/// * a leading 32-byte empty entry (type 0, name 0, size 0) acting as sentinel,
/// * per-type `MemoryFlags` (icons `0x1010`, icon group `0x1030`, version `0x0030`),
/// * DWORD padding after every entry.
fn build_res(resources: &[Resource]) -> Vec<u8> {
    let mut out = Vec::new();

    // Sentinel entry: DataSize 0, HeaderSize 32, ordinal type 0 and name 0.
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0xFFFFu16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 16]);

    for (type_id, id, data) in resources {
        let memory_flags: u16 = match *type_id {
            RT_ICON => 0x1010,       // MOVEABLE | DISCARDABLE
            RT_GROUP_ICON => 0x1030, // MOVEABLE | PURE | DISCARDABLE
            RT_VERSION => 0x0030,    // MOVEABLE | PURE
            RT_MANIFEST => 0x0030,   // MOVEABLE | PURE
            _ => 0x1030,
        };
        let header_size: u32 = 4 + 4 + 4 + 4 + 4 + 2 + 2 + 4 + 4;
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&header_size.to_le_bytes());
        out.extend_from_slice(&0xFFFFu16.to_le_bytes());
        out.extend_from_slice(&type_id.to_le_bytes());
        out.extend_from_slice(&0xFFFFu16.to_le_bytes());
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
        out.extend_from_slice(&memory_flags.to_le_bytes());
        out.extend_from_slice(&LANG_EN_US.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // Version
        out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
        out.extend_from_slice(data);
        // rc.exe pads every entry to a DWORD boundary; link.exe expects the same.
        out.resize(align4(out.len()), 0);
    }
    out
}

/// Writes one `IMAGE_RESOURCE_DIRECTORY` plus its id entries. `entries` holds
/// `(id, target offset inside .rsrc, is_subdirectory)`.
fn write_dir(buf: &mut [u8], dir_off: usize, entries: &[(u32, usize, bool)]) {
    put_u32(buf, dir_off + 8, 0); // TimeDateStamp
    put_u16(buf, dir_off + 12, 0); // NumberOfNamedEntries
    put_u16(buf, dir_off + 14, entries.len() as u16);
    for (index, &(id, target, is_subdir)) in entries.iter().enumerate() {
        let field = dir_off + 16 + 8 * index;
        put_u32(buf, field, id);
        // Directory offsets stay section-relative; only data entries hold RVAs.
        let offset = target as u32 | if is_subdir { 0x8000_0000 } else { 0 };
        put_u32(buf, field + 4, offset);
    }
}

/// COFF object with a `.rsrc` section, accepted by `ld` on GNU targets.
fn build_coff_rsrc(resources: &[Resource]) -> Vec<u8> {
    // Resource tree: root -> type -> id -> language -> data entry -> payload.
    let mut types: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
    for (index, (type_id, _, _)) in resources.iter().enumerate() {
        types.entry(*type_id).or_default().push(index);
    }

    let mut cursor = 16 + 8 * types.len();
    let mut type_dirs = BTreeMap::new();
    for (type_id, members) in &types {
        type_dirs.insert(*type_id, cursor);
        cursor += 16 + 8 * members.len();
    }
    let mut lang_dirs = vec![0usize; resources.len()];
    for slot in &mut lang_dirs {
        *slot = cursor;
        cursor += 24;
    }
    let mut data_entries = vec![0usize; resources.len()];
    for slot in &mut data_entries {
        *slot = cursor;
        cursor += 16;
    }

    let mut blob_offsets = vec![0usize; resources.len()];
    cursor = align4(cursor);
    for (index, (_, _, data)) in resources.iter().enumerate() {
        blob_offsets[index] = cursor;
        cursor += data.len();
        cursor = align4(cursor);
    }
    let total = cursor;

    let mut buf = vec![0u8; total];
    // Fields whose value is an RVA once the section is placed: (offset, addend).
    let mut relocs: Vec<usize> = Vec::with_capacity(resources.len());

    let root_entries: Vec<(u32, usize, bool)> = types
        .keys()
        .map(|type_id| (u32::from(*type_id), type_dirs[type_id], true))
        .collect();
    write_dir(&mut buf, 0, &root_entries);
    for (type_id, members) in &types {
        let entries: Vec<(u32, usize, bool)> = members
            .iter()
            .map(|&i| (u32::from(resources[i].1), lang_dirs[i], true))
            .collect();
        write_dir(&mut buf, type_dirs[type_id], &entries);
        for &i in members {
            write_dir(
                &mut buf,
                lang_dirs[i],
                &[(u32::from(LANG_EN_US), data_entries[i], false)],
            );
            put_u32(&mut buf, data_entries[i], blob_offsets[i] as u32);
            put_u32(&mut buf, data_entries[i] + 4, resources[i].2.len() as u32);
            relocs.push(data_entries[i]);
            let (start, len) = (blob_offsets[i], resources[i].2.len());
            buf[start..start + len].copy_from_slice(&resources[i].2);
        }
    }

    let mut out = Vec::with_capacity(60 + total + 10 * relocs.len() + 18);
    let raw_off = 20 + 40;
    let reloc_off = raw_off + total;
    let sym_off = reloc_off + 10 * relocs.len();

    // COFF file header (AMD64, one section, one symbol).
    out.extend_from_slice(&0x8664u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(sym_off as u32).to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    // Section header: ".rsrc", 16-byte alignment, initialised data, readable.
    out.extend_from_slice(b".rsrc\0\0\0");
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(raw_off as u32).to_le_bytes());
    out.extend_from_slice(&(reloc_off as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(relocs.len() as u16).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0x4050_0040u32.to_le_bytes());

    out.extend_from_slice(&buf);
    for &field in &relocs {
        // The addend lives in-place in the section data; IMAGE_REL_AMD64_ADDR32NB = 3.
        out.extend_from_slice(&(field as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&3u16.to_le_bytes());
    }

    // One static symbol naming the section, so the relocations have a base.
    out.extend_from_slice(b".rsrc\0\0\0");
    out.extend_from_slice(&0u32.to_le_bytes()); // Value
    out.extend_from_slice(&1i16.to_le_bytes()); // SectionNumber
    out.extend_from_slice(&0u16.to_le_bytes()); // Type
    out.push(3); // StorageClass: STATIC
    out.push(0); // NumberOfAuxSymbols
    out
}
