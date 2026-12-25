//! A profile: what Underglass knows about one exact guest kernel before it
//! looks at a machine. Symbols come from the kernel image's own tables,
//! structure layouts from BTF built with the image's configuration and compiler.
//! Nothing in it is taken from inside a machine.

mod btf;
mod builtin;
mod bzimage;
mod elf;
mod error;
mod kallsyms;
mod make;
mod profile;
mod symbols;
mod types;

pub use builtin::builtin;
pub use error::ProfileError;
pub use make::{REQUIRED_SYMBOLS, REQUIRED_TYPES, make};
pub use profile::{FORMAT, Profile};
pub use symbols::{Symbol, Symbols};
pub use types::{Field, Layout, TypeTable};

/// The layouts in raw BTF, or in the `.BTF` section of an ELF file.
pub use btf::parse as parse_btf;
/// The symbol table of a kernel image, read from its `kallsyms` tables.
pub use kallsyms::decode as decode_kallsyms;
