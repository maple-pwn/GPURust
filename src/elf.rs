//! Little-endian x86-64 ELF objects. All branches and calls stay inside
//! a single text section, so moving that section preserves their displacements.
use std::collections::HashSet;

const HEADER: usize = 64;
const SECTION: usize = 64;
const SYMBOL: usize = 24;
const NAMES: &[u8] = b"\0.text\0.symtab\0.strtab\0.shstrtab\0.note.GNU-stack\0";

fn put16(buf: &mut [u8], at: usize, value: u16) {
    buf[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put32(buf: &mut [u8], at: usize, value: u32) {
    buf[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put64(buf: &mut [u8], at: usize, value: usize) {
    buf[at..at + 8].copy_from_slice(&(value as u64).to_le_bytes());
}

fn section(name: &str, kind: u32, offset: usize, size: usize, align: usize) -> [u8; SECTION] {
    let mut sh = [0; SECTION];
    // Only fixed section names from this module are passed here.
    let index = NAMES
        .windows(name.len())
        .position(|w| w == name.as_bytes())
        .unwrap();
    put32(&mut sh, 0, index as u32);
    put32(&mut sh, 4, kind);
    put64(&mut sh, 24, offset);
    put64(&mut sh, 32, size);
    put64(&mut sh, 48, align);
    sh
}

/// Each symbol is a name, byte offset in text, byte length and export flag.
pub fn object(text: &[u8], symbols: &[(&str, usize, usize, bool)]) -> Result<Vec<u8>, String> {
    let mut out = vec![0; HEADER];
    out[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    put16(&mut out, 16, 1); // ET_REL
    put16(&mut out, 18, 62); // EM_X86_64
    put32(&mut out, 20, 1);
    put16(&mut out, 52, HEADER as u16);
    put16(&mut out, 58, SECTION as u16);
    put16(&mut out, 60, 6);
    put16(&mut out, 62, 4); // .shstrtab

    let mut code = section(".text", 1, out.len(), text.len(), 16);
    put64(&mut code, 8, 0x6); // SHF_ALLOC | SHF_EXECINSTR
    out.extend_from_slice(text);
    out.resize(out.len().next_multiple_of(8), 0);

    let start = out.len();
    out.extend_from_slice(&[0; SYMBOL]); // Mandatory null symbol.
    let mut strings = vec![0];
    let mut seen = HashSet::new();
    let mut first_global = 1u32;
    // ELF requires all locals to precede the globals. Leave text order intact.
    for global in [false, true] {
        for &(name, offset, size, exported) in symbols {
            if exported != global {
                continue;
            }
            if name.is_empty() || name.as_bytes().contains(&0) {
                return Err("invalid ELF function name".into());
            }
            if !seen.insert(name) {
                return Err(format!("duplicate symbol '{name}'"));
            }
            if size == 0 || offset > text.len() || size > text.len() - offset {
                return Err(format!("invalid text range for '{name}'"));
            }
            let mut sym = [0; SYMBOL];
            let idx = u32::try_from(strings.len()).map_err(|_| "ELF string table too large")?;
            put32(&mut sym, 0, idx);
            strings.extend_from_slice(name.as_bytes());
            strings.push(0);
            sym[4] = (u8::from(global) << 4) | 2; // STB_LOCAL/GLOBAL and STT_FUNC
            put16(&mut sym, 6, 1); // .text
            put64(&mut sym, 8, offset);
            put64(&mut sym, 16, size);
            out.extend_from_slice(&sym);
            if !global {
                first_global = first_global
                    .checked_add(1)
                    .ok_or("too many local symbols")?;
            }
        }
    }

    let mut syms = section(".symtab", 2, start, out.len() - start, 8);
    put32(&mut syms, 40, 3); // .strtab
    put32(&mut syms, 44, first_global);
    put64(&mut syms, 56, SYMBOL);
    let names = section(".strtab", 3, out.len(), strings.len(), 1);
    out.extend_from_slice(&strings);
    let sections = section(".shstrtab", 3, out.len(), NAMES.len(), 1);
    out.extend_from_slice(NAMES);
    // The empty GNU stack note has no SHF_EXECINSTR flag.
    let stack = section(".note.GNU-stack", 1, out.len(), 0, 1);
    let table = out.len().next_multiple_of(8);
    put64(&mut out, 40, table);
    out.resize(table, 0);
    for sh in [[0; SECTION], code, syms, names, sections, stack] {
        out.extend_from_slice(&sh);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(data: &[u8], i: usize) -> usize {
        u64::from_le_bytes(data[i..i + 8].try_into().unwrap()) as usize
    }

    #[test]
    fn locals_precede_exports_even_if_code_order_differs() {
        let data = object(
            &[0xc3, 0xc3],
            &[("entry", 0, 1, true), ("helper", 1, 1, false)],
        )
        .unwrap();
        assert_eq!(&data[..4], b"\x7fELF");
        let table = word(&data, 40);
        assert_eq!(data.len(), table + 6 * SECTION);
        let syms = table + 2 * SECTION;
        assert_eq!(&data[syms + 44..syms + 48], &2u32.to_le_bytes());
        let local = word(&data, syms + 24) + SYMBOL;
        assert_eq!(data[local + 4], 2);
        assert_eq!(word(&data, local + 8), 1);
        assert_eq!(data[local + SYMBOL + 4], 0x12);
        assert_eq!(word(&data, local + SYMBOL + 8), 0);
        assert_eq!(word(&data, table + 5 * SECTION + 8), 0);
    }

    #[test]
    fn invalid_symbols_are_rejected() {
        for (name, offset, size) in [
            ("", 0, 1),
            ("a\0b", 0, 1),
            ("a", 0, 0),
            ("a", usize::MAX, 2),
            ("a", 1, usize::MAX),
        ] {
            assert!(object(&[0xc3], &[(name, offset, size, false)]).is_err());
        }
        assert!(object(&[0xc3], &[("x", 0, 1, false), ("x", 0, 1, true)]).is_err());
    }
}
