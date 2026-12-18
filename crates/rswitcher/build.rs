//! Embeds the application manifest (`RT_MANIFEST`) and the application icon
//! (`RT_ICON` + `RT_GROUP_ICON`) as Win32 resources.
//!
//! A resource compiler (`windres`/`rc.exe`) is not guaranteed to be installed
//! on contributor machines, so the COFF object holding the `.rsrc` section is
//! generated here in pure Rust and linked into the binary. The manifest and
//! icon then travel inside `rswitcher.exe`, so comctl32 v6 visual styles and
//! the embedded icon work even when the executable is copied around on its
//! own.

use std::{env, fs, path::PathBuf};

const MANIFEST: &[u8] = include_bytes!("rswitcher.exe.manifest");
const ICON: &[u8] = include_bytes!("../../data/icons/rswitcher.ico");

/// Resource id 1: `CREATEPROCESS_MANIFEST_RESOURCE_ID`.
const MANIFEST_ID: u32 = 1;
/// Resource id 1: the group icon (`IDI_APPLICATION`-style main icon).
const GROUP_ICON_ID: u32 = 1;
/// Neutral/en-US language id.
const LANGUAGE_ID: u32 = 0x0409;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const RT_MANIFEST: u32 = 24;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=rswitcher.exe.manifest");
    println!("cargo:rerun-if-changed=../../data/icons/rswitcher.ico");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let object = out_dir.join("rswitcher_resources.o");
    fs::write(&object, coff_resources(&build_resources()))
        .expect("cannot write the resource object");
    println!("cargo:rustc-link-arg-bins={}", object.display());
}

/// A single leaf resource blob plus the metadata needed to place it.
struct Resource {
    kind: u32,
    id: u32,
    data: Vec<u8>,
}

/// Parsed `ICONDIR` / `ICONDIRENTRY` view of `rswitcher.ico`.
struct IconEntry<'a> {
    /// The first 12 bytes of the ICO directory entry (width..bytesInRes).
    header: &'a [u8],
    image: &'a [u8],
}

fn parse_ico(ico: &[u8]) -> Vec<IconEntry<'_>> {
    assert!(
        ico.len() >= 6 && ico[0..2] == [0, 0] && ico[2..4] == [1, 0],
        "data/icons/rswitcher.ico is not a valid .ico file"
    );
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(count > 0, "data/icons/rswitcher.ico has no images");
    let mut entries = Vec::with_capacity(count);
    for index in 0..count {
        let base = 6 + index * 16;
        assert!(base + 16 <= ico.len(), "truncated ICO directory entry");
        let len = u32::from_le_bytes(ico[base + 8..base + 12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(ico[base + 12..base + 16].try_into().unwrap()) as usize;
        assert!(
            offset.checked_add(len).is_some_and(|end| end <= ico.len()),
            "ICO image {} points outside the file",
            index
        );
        entries.push(IconEntry {
            header: &ico[base..base + 12],
            image: &ico[offset..offset + len],
        });
    }
    entries
}

/// Builds the `RT_GROUP_ICON` payload (`GRPICONDIR` + `GRPICONDIRENTRY`s).
///
/// The first 12 bytes of every ICO directory entry are identical to a group
/// icon entry; the trailing 4-byte image offset is replaced by the 2-byte
/// `RT_ICON` resource id.
fn group_icon(entries: &[IconEntry<'_>]) -> Vec<u8> {
    let mut data = Vec::with_capacity(6 + 14 * entries.len());
    push_u16(&mut data, 0); // Reserved
    push_u16(&mut data, 1); // Type: icon
    push_u16(&mut data, entries.len() as u16);
    for (index, entry) in entries.iter().enumerate() {
        data.extend_from_slice(entry.header);
        push_u16(&mut data, (index + 1) as u16); // RT_ICON id
    }
    data
}

/// Collects all leaf resources, sorted by type.
fn build_resources() -> Vec<Resource> {
    let entries = parse_ico(ICON);
    let mut resources = Vec::with_capacity(entries.len() + 2);
    for (index, entry) in entries.iter().enumerate() {
        resources.push(Resource {
            kind: RT_ICON,
            id: (index + 1) as u32,
            data: entry.image.to_vec(),
        });
    }
    resources.push(Resource {
        kind: RT_GROUP_ICON,
        id: GROUP_ICON_ID,
        data: group_icon(&entries),
    });
    resources.push(Resource {
        kind: RT_MANIFEST,
        id: MANIFEST_ID,
        data: MANIFEST.to_vec(),
    });
    resources
}

/// Minimal AMD64 COFF object with a single `.rsrc` section.
///
/// Every `IMAGE_RESOURCE_DATA_ENTRY.OffsetToData` must be an RVA in the final
/// image, but the section address is only known to the linker. One
/// `IMAGE_REL_AMD64_ADDR32NB` relocation per data entry against the section
/// symbol lets the linker add the `.rsrc` RVA to the section-relative offset
/// stored in the field (PE relocations are REL-style: the field value is the
/// addend).
fn coff_resources(resources: &[Resource]) -> Vec<u8> {
    let (section, relocations) = resource_section(resources);
    let data_len = section.len() as u32;
    let raw_ptr = 60u32; // 20-byte file header + 40-byte section header
    let reloc_ptr = raw_ptr + data_len;
    let reloc_size = 10 * relocations.len() as u32;
    let symbol_ptr = reloc_ptr + reloc_size;
    let symbol_count = 1u32;

    let mut object = Vec::new();

    // COFF file header.
    push_u16(&mut object, 0x8664); // IMAGE_FILE_MACHINE_AMD64
    push_u16(&mut object, 1); // NumberOfSections
    push_u32(&mut object, 0); // TimeDateStamp
    push_u32(&mut object, symbol_ptr); // PointerToSymbolTable
    push_u32(&mut object, symbol_count); // NumberOfSymbols
    push_u16(&mut object, 0); // SizeOfOptionalHeader
    push_u16(&mut object, 0); // Characteristics

    // Section header.
    object.extend_from_slice(b".rsrc\0\0\0");
    push_u32(&mut object, data_len); // VirtualSize
    push_u32(&mut object, 0); // VirtualAddress
    push_u32(&mut object, data_len); // SizeOfRawData
    push_u32(&mut object, raw_ptr); // PointerToRawData
    push_u32(&mut object, reloc_ptr); // PointerToRelocations
    push_u32(&mut object, 0); // PointerToLinenumbers
    push_u16(&mut object, relocations.len() as u16); // NumberOfRelocations
    push_u16(&mut object, 0); // NumberOfLinenumbers
    push_u32(&mut object, 0x4000_0040); // IMAGE_SCN_CNT_INITIALIZED_DATA | MEM_READ

    debug_assert_eq!(object.len(), raw_ptr as usize);
    object.extend_from_slice(&section);

    // Relocations: ADDR32NB against the section symbol at each OffsetToData.
    for offset in relocations {
        push_u32(&mut object, offset);
        push_u32(&mut object, 0); // SymbolTableIndex
        push_u16(&mut object, 0x0003); // IMAGE_REL_AMD64_ADDR32NB
    }

    // Symbol table: one static section symbol.
    object.extend_from_slice(b".rsrc\0\0\0");
    push_u32(&mut object, 0); // Value
    push_u16(&mut object, 1); // SectionNumber (1-based)
    push_u16(&mut object, 0); // Type
    object.push(3); // IMAGE_SYM_CLASS_STATIC
    object.push(0); // NumberOfAuxSymbols

    // Empty string table (its first dword is the table size).
    push_u32(&mut object, 4);

    object
}

/// Resource directory tree: type → name → language → data entry → data.
///
/// Returns the `.rsrc` section bytes and the section-relative offsets of every
/// `IMAGE_RESOURCE_DATA_ENTRY.OffsetToData` field that needs a relocation.
fn resource_section(resources: &[Resource]) -> (Vec<u8>, Vec<u32>) {
    const SUBDIRECTORY: u32 = 0x8000_0000;

    // Group resources by type, preserving sorted order of type ids and ids.
    let mut grouped: Vec<(u32, Vec<&Resource>)> = Vec::new();
    for resource in resources {
        match grouped.last_mut() {
            Some((kind, list)) if *kind == resource.kind => list.push(resource),
            _ => grouped.push((resource.kind, vec![resource])),
        }
    }
    grouped.sort_by_key(|(kind, _)| *kind);
    for (_, list) in &mut grouped {
        list.sort_by_key(|resource| resource.id);
    }

    // Phase 1: compute directory/data offsets.
    let root_size = 16 + 8 * grouped.len() as u32;
    let mut cursor = root_size;
    let mut type_dirs = Vec::with_capacity(grouped.len());
    for (_, list) in &grouped {
        type_dirs.push(cursor);
        cursor += 16 + 8 * list.len() as u32;
    }
    let mut name_dirs = Vec::with_capacity(grouped.len());
    for (_, list) in &grouped {
        let mut dirs = Vec::with_capacity(list.len());
        for _ in list {
            dirs.push(cursor);
            cursor += 16 + 8; // one language entry
        }
        name_dirs.push(dirs);
    }
    let data_entries_start = cursor;
    let mut leaves = Vec::new();
    for ((kind, list), dirs) in grouped.iter().zip(&name_dirs) {
        for (resource, name_dir) in list.iter().zip(dirs) {
            leaves.push((*kind, resource.id, *name_dir, resource));
        }
    }
    let data_entry_count = leaves.len();
    cursor += 16 * data_entry_count as u32;

    let mut data_offsets = Vec::with_capacity(leaves.len());
    for (.., resource) in &leaves {
        cursor = align4(cursor);
        data_offsets.push(cursor);
        cursor += resource.data.len() as u32;
    }

    // Phase 2: emit the section.
    let mut section = Vec::with_capacity(cursor as usize);
    let mut relocations = Vec::with_capacity(data_entry_count);

    // Root directory.
    push_dir_header(&mut section, grouped.len() as u16);
    for (index, (kind, _)) in grouped.iter().enumerate() {
        push_dir_entry(&mut section, *kind, SUBDIRECTORY | type_dirs[index]);
    }
    debug_assert_eq!(section.len(), root_size as usize);

    // Type directories.
    for (index, ((_, list), &type_dir)) in grouped.iter().zip(&type_dirs).enumerate() {
        debug_assert_eq!(section.len(), type_dir as usize);
        push_dir_header(&mut section, list.len() as u16);
        for (item, resource) in list.iter().enumerate() {
            push_dir_entry(
                &mut section,
                resource.id,
                SUBDIRECTORY | name_dirs[index][item],
            );
        }
    }

    // Name directories (one language entry each).
    let mut leaf_index = 0usize;
    for dirs in &name_dirs {
        for &name_dir in dirs {
            debug_assert_eq!(section.len(), name_dir as usize);
            let data_entry = data_entries_start + 16 * leaf_index as u32;
            push_dir_header(&mut section, 1);
            push_dir_entry(&mut section, LANGUAGE_ID, data_entry);
            leaf_index += 1;
        }
    }
    debug_assert_eq!(section.len(), data_entries_start as usize);

    // Data entries. The offset field is relocated by the linker to an RVA.
    for (index, ((_, _, _, resource), &offset)) in leaves.iter().zip(&data_offsets).enumerate() {
        let entry_offset = data_entries_start + 16 * index as u32;
        debug_assert_eq!(section.len(), entry_offset as usize);
        relocations.push(entry_offset);
        push_u32(&mut section, offset);
        push_u32(&mut section, resource.data.len() as u32);
        push_u32(&mut section, 0); // CodePage
        push_u32(&mut section, 0); // Reserved
    }

    // Resource data, DWORD-aligned.
    for (resource, &offset) in leaves.iter().map(|(.., r)| r).zip(&data_offsets) {
        let pad = offset as usize - section.len();
        debug_assert!(pad < 4);
        section.resize(offset as usize, 0);
        section.extend_from_slice(&resource.data);
    }
    debug_assert_eq!(section.len(), cursor as usize);

    (section, relocations)
}

fn align4(value: u32) -> u32 {
    (value + 3) & !3
}

fn push_dir_header(out: &mut Vec<u8>, id_entries: u16) {
    push_u32(out, 0); // Characteristics
    push_u32(out, 0); // TimeDateStamp
    push_u16(out, 0); // MajorVersion
    push_u16(out, 0); // MinorVersion
    push_u16(out, 0); // NumberOfNamedEntries
    push_u16(out, id_entries);
}

fn push_dir_entry(out: &mut Vec<u8>, id: u32, offset: u32) {
    push_u32(out, id);
    push_u32(out, offset);
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}
