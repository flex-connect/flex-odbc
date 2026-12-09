//! Proves the real C ABI: loads `flex_odbc.dll` the way an ODBC Driver Manager
//! would and calls the exported symbols through their function pointers.
//!
//! Build the driver and the mock sidecar first (`scripts/test.ps1` does both).
//! Override the DLL location with `FLEX_ODBC_DLL`.

#![allow(non_snake_case)]

mod common;

use common::*;

/// The checked-in driver export surface, shared with client-simulator and
/// `scripts/test.ps1`: one symbol per line, with an optional `direct` token.
const EXPORTED_SYMBOLS: &str = include_str!("../exported-symbols.txt");

/// Parse the shared export list: the first whitespace-delimited token is the
/// symbol, blank and `#` lines are skipped, and the only allowed second token is
/// exactly `direct`.
fn parse_export_list(text: &str) -> Vec<&str> {
    let mut symbols = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let symbol = fields.next().expect("an export line names a symbol");
        if let Some(token) = fields.next() {
            assert!(
                token == "direct" && fields.next().is_none(),
                "exported-symbols.txt line {} has an invalid token: {line}",
                index + 1
            );
        }
        symbols.push(symbol);
    }
    symbols
}

/// The names in `expected` that `actual` lacks, and the names in `actual` that
/// `expected` lacks. Comparison is set-based and names are unique.
fn compare_exports(expected: &[&str], actual: &[&str]) -> (Vec<String>, Vec<String>) {
    let missing = expected
        .iter()
        .filter(|name| !actual.contains(name))
        .map(|name| (*name).to_string())
        .collect();
    let unexpected = actual
        .iter()
        .filter(|name| !expected.contains(name))
        .map(|name| (*name).to_string())
        .collect();
    (missing, unexpected)
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, String> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| format!("PE file is truncated at offset {offset}"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| format!("PE file is truncated at offset {offset}"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

/// Enumerate the names in a PE image's export directory by reading the file
/// bytes. Handles both PE32 and PE32+; libloading alone cannot report extras.
fn pe_export_names(bytes: &[u8]) -> Result<Vec<String>, String> {
    if bytes.get(0..2) != Some(b"MZ") {
        return Err("missing MZ signature".to_string());
    }
    let pe_offset = read_u32(bytes, 0x3C)? as usize;
    if bytes.get(pe_offset..pe_offset + 4) != Some(b"PE\0\0") {
        return Err("missing PE signature".to_string());
    }

    let coff = pe_offset + 4;
    let number_of_sections = read_u16(bytes, coff + 2)? as usize;
    let optional_size = read_u16(bytes, coff + 16)? as usize;
    let optional = coff + 20;

    // The data directories sit after different-sized fixed optional headers in
    // PE32 and PE32+.
    let (directories, number_of_directories) = match read_u16(bytes, optional)? {
        0x10B => (96, 92),
        0x20B => (112, 108),
        magic => return Err(format!("unknown PE optional header magic 0x{magic:04X}")),
    };
    if read_u32(bytes, optional + number_of_directories)? == 0 {
        return Ok(Vec::new());
    }
    let export_rva = read_u32(bytes, optional + directories)? as usize;
    let export_size = read_u32(bytes, optional + directories + 4)? as usize;
    if export_rva == 0 || export_size == 0 {
        return Ok(Vec::new());
    }

    let sections = optional + optional_size;
    let mut section_ranges = Vec::with_capacity(number_of_sections);
    for index in 0..number_of_sections {
        let header = sections + index * 40;
        let virtual_address = read_u32(bytes, header + 12)? as usize;
        let raw_size = read_u32(bytes, header + 16)? as usize;
        let raw_pointer = read_u32(bytes, header + 20)? as usize;
        section_ranges.push((virtual_address, raw_size, raw_pointer));
    }
    let rva_to_offset = |rva: usize| -> Result<usize, String> {
        for &(virtual_address, raw_size, raw_pointer) in &section_ranges {
            if rva >= virtual_address && rva < virtual_address + raw_size {
                return Ok(raw_pointer + (rva - virtual_address));
            }
        }
        Err(format!("RVA 0x{rva:X} is not in any section"))
    };

    let export = rva_to_offset(export_rva)?;
    let number_of_names = read_u32(bytes, export + 24)? as usize;
    let address_of_names = rva_to_offset(read_u32(bytes, export + 32)? as usize)?;

    let mut names = Vec::with_capacity(number_of_names);
    for index in 0..number_of_names {
        let name_rva = read_u32(bytes, address_of_names + index * 4)? as usize;
        let name_offset = rva_to_offset(name_rva)?;
        let rest = bytes
            .get(name_offset..)
            .ok_or_else(|| format!("export name at offset {name_offset} is out of bounds"))?;
        let length = rest
            .iter()
            .position(|&byte| byte == 0)
            .ok_or_else(|| format!("export name at offset {name_offset} is unterminated"))?;
        let name = std::str::from_utf8(&rest[..length])
            .map_err(|error| format!("export name is not UTF-8: {error}"))?;
        names.push(name.to_string());
    }
    Ok(names)
}

#[test]
fn exports_all_entrypoints() {
    let library = library();

    for name in parse_export_list(EXPORTED_SYMBOLS) {
        let mut terminated = name.as_bytes().to_vec();
        terminated.push(0);
        // SAFETY: the placeholder signature is never called; we only verify the
        // symbol exists in the export table.
        let symbol: Result<Symbol<'_, unsafe extern "system" fn()>, _> =
            unsafe { library.get(&terminated) };
        assert!(symbol.is_ok(), "missing export: {name}");
    }
}

#[test]
fn exports_match_the_checked_in_list() {
    let expected = parse_export_list(EXPORTED_SYMBOLS);
    let path = dll_path();
    let bytes = std::fs::read(&path)
        .unwrap_or_else(|error| panic!("could not read {}: {error}", path.display()));
    let actual: Vec<String> = pe_export_names(&bytes)
        .unwrap_or_else(|error| {
            panic!(
                "could not parse the PE exports of {}: {error}",
                path.display()
            )
        })
        .into_iter()
        .filter(|name| name.starts_with("SQL"))
        .collect();
    let actual: Vec<&str> = actual.iter().map(String::as_str).collect();

    let (missing, unexpected) = compare_exports(&expected, &actual);
    assert!(
        missing.is_empty(),
        "missing exports: {}",
        missing.join(", ")
    );
    assert!(
        unexpected.is_empty(),
        "unexpected exports: {}",
        unexpected.join(", ")
    );
    eprintln!("abi tests: {} driver exports match", expected.len());
}

#[test]
fn compare_exports_reports_both_directions() {
    let expected = ["SQLAllocHandle", "SQLFreeHandle"];

    let actual = ["SQLAllocHandle", "SQLFreeHandle", "SQLAccidental"];
    let (missing, unexpected) = compare_exports(&expected, &actual);
    assert!(missing.is_empty(), "unexpected missing: {missing:?}");
    assert_eq!(unexpected, ["SQLAccidental"]);

    let actual = ["SQLAllocHandle"];
    let (missing, unexpected) = compare_exports(&expected, &actual);
    assert_eq!(missing, ["SQLFreeHandle"]);
    assert!(unexpected.is_empty(), "unexpected extras: {unexpected:?}");
}

#[test]
fn export_list_is_well_formed() {
    let symbols = parse_export_list(EXPORTED_SYMBOLS);
    assert!(!symbols.is_empty(), "the export list is empty");
    let mut seen = std::collections::HashSet::new();
    for symbol in &symbols {
        assert!(
            symbol.starts_with("SQL"),
            "{symbol} is not a SQL-prefixed export"
        );
        assert!(seen.insert(*symbol), "{symbol} is listed more than once");
    }
}

#[test]
#[should_panic(expected = "invalid token")]
fn export_list_rejects_an_unknown_token() {
    let _ = parse_export_list("SQLFoo bogus\n");
}
