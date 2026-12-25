//! A wrong address or a wrong offset makes every later answer a lie, so the two
//! readers are checked against tables written the way their producers write them.

use ug_profile::{Field, Profile, Symbols, decode_kallsyms, parse_btf};

fn align(image: &mut Vec<u8>) {
    image.resize(image.len().next_multiple_of(8), 0);
}

/// The sections of `scripts/kallsyms.c`, each byte of a name its own token
/// but `T` + `x`, which shows that tokens are expanded.
fn tables(names: &[String], base: u64) -> Vec<u8> {
    let mut image = vec![0x55; 64];
    align(&mut image);
    image.extend((names.len() as u32).to_le_bytes());
    align(&mut image);
    let (mut stream, mut markers) = (Vec::new(), Vec::new());
    for (i, name) in names.iter().enumerate() {
        if i % 256 == 0 {
            markers.push(stream.len() as u32);
        }
        let bytes = name.replace("Tx", "\u{1}").into_bytes();
        stream.push(bytes.len() as u8);
        stream.extend(bytes);
    }
    image.extend(&stream);
    align(&mut image);
    image.extend(markers.iter().flat_map(|m| m.to_le_bytes()));
    align(&mut image);
    let mut index = Vec::new();
    let table_start = image.len();
    for token in 0..=255u8 {
        index.push((image.len() - table_start) as u16);
        match token {
            1 => image.extend(b"Tx"),
            32..127 => image.push(token),
            _ => image.push(b'?'),
        }
        image.push(0);
    }
    align(&mut image);
    image.extend(index.iter().flat_map(|i| i.to_le_bytes()));
    align(&mut image);
    for i in 0..names.len() as u32 {
        image.extend((i * 16).to_le_bytes());
    }
    align(&mut image);
    image.extend(base.to_le_bytes());
    image.extend([0x55; 600]);
    image
}

#[test]
fn symbols_come_out_of_the_image_with_their_addresses() {
    let names: Vec<String> = (0..700).map(|i| format!("Tx_function_{i}")).collect();
    let base = 0xffff_ffff_8100_0000;
    let found = decode_kallsyms(&tables(&names, base)).unwrap();
    assert_eq!(found.len(), 700);
    assert_eq!(found[699].address, base + 699 * 16);
    assert_eq!(
        (found[699].kind, found[699].name.as_str()),
        ('T', "x_function_699")
    );
    let symbols = Symbols::new(found);
    let (symbol, into) = symbols.at(base + 16 * 3 + 5).unwrap();
    assert_eq!((symbol.name.as_str(), into), ("x_function_3", 5));
}

/// Types and strings of a BTF blob, written by hand.
#[derive(Default)]
struct Btf {
    types: Vec<u32>,
    strings: Vec<u8>,
}

impl Btf {
    fn name(&mut self, text: &str) -> u32 {
        if self.strings.is_empty() {
            self.strings.push(0);
        }
        if text.is_empty() {
            return 0;
        }
        let at = self.strings.len() as u32;
        self.strings.extend(text.bytes());
        self.strings.push(0);
        at
    }

    fn add(&mut self, name: &str, kind: u32, flag: u32, length: u32, word: u32, rest: &[u32]) {
        let name = self.name(name);
        self.types
            .extend([name, flag << 31 | kind << 24 | length, word]);
        self.types.extend(rest);
    }

    fn bytes(&self) -> Vec<u8> {
        let types = self.types.len() as u32 * 4;
        let mut out = vec![0x9f, 0xeb, 1, 0];
        for word in [24, 0, types, types, self.strings.len() as u32] {
            out.extend(word.to_le_bytes());
        }
        out.extend(self.types.iter().flat_map(|w| w.to_le_bytes()));
        out.extend(&self.strings);
        out
    }
}

#[test]
fn fields_inside_nameless_structures_and_bit_fields_land_where_they_are() {
    let mut btf = Btf::default();
    btf.add("unsigned char", 1, 0, 0, 1, &[8]); // 1
    btf.add("long unsigned int", 1, 0, 0, 8, &[64]); // 2
    let (a, b) = (btf.name("flags"), btf.name("level"));
    btf.add("", 4, 1, 2, 1, &[a, 1, 5 << 24, b, 1, 3 << 24 | 5]); // 3: bits
    let n = btf.name("next");
    btf.add("", 4, 0, 1, 8, &[n, 2, 0]); // 4: nameless
    let (f, i) = (btf.name("fifo"), btf.name("info"));
    btf.add("tty", 4, 0, 3, 32, &[0, 3, 64, f, 4, 128, i, 6, 192]); // 5
    btf.add("", 2, 0, 0, 5, &[]); // 6: pointer to tty
    let table = parse_btf(&btf.bytes()).unwrap();

    let field = |name: &str| table.field("tty", name).unwrap().clone();
    let level = Field {
        offset: 8,
        size: 1,
        ty: "u8".into(),
        bits: Some((5, 3)),
    };
    assert_eq!(field("level"), level);
    assert_eq!(field("fifo").ty, "tty.fifo");
    assert_eq!(field("fifo").offset, 16);
    assert_eq!(table.field("tty.fifo", "next").unwrap().size, 8);
    assert_eq!(field("info").points_to(), Some("tty"));
}

#[test]
fn a_profile_reads_back_as_it_was_written() {
    let mut btf = Btf::default();
    btf.add("char", 1, 0, 0, 1, &[8]);
    let symbols = decode_kallsyms(&tables(
        &(0..300).map(|i| format!("Dsymbol_{i}")).collect::<Vec<_>>(),
        0xffff_ffff_8100_0000,
    ))
    .unwrap();
    let profile = Profile {
        format: ug_profile::FORMAT,
        release: "6.18.66".into(),
        banner: "Linux version 6.18.66".into(),
        image_sha256: "272533ab".repeat(8),
        config: [("CONFIG_HZ".into(), "1000".into())].into(),
        symbols: Symbols::new(symbols),
        types: parse_btf(&btf.bytes()).unwrap(),
    };
    let mut written = Vec::new();
    profile.save(&mut written).unwrap();
    let read = Profile::load(written.as_slice()).unwrap();
    assert_eq!(read.id(), "6.18.66-272533ab");
    assert_eq!(
        read.symbols.address("symbol_299"),
        profile.symbols.address("symbol_299")
    );
}
