//! `xarray` and `idr`: the radix trees the kernel keeps its numbered things in.

use crate::error::KernelError;
use crate::kernel::Kernel;

/// 6 bits a level over 64-bit indices.
const DEEPEST: u32 = 11;
const MOST: usize = 1 << 20;
/// Nodes of one tree: four million ids of 64 to a node, the most a kernel
/// gives out. A node that leads back to itself reaches this and stops; a bound
/// on the depth alone would let it be walked 64 to the 11th times.
const MOST_NODES: usize = 1 << 17;

/// An entry that points to a node (`xa_is_node`).
fn node_of(entry: u64) -> Option<u64> {
    (entry & 3 == 2 && entry > 4096).then(|| entry - 2)
}

impl Kernel {
    fn descend(
        &self,
        entry: u64,
        index: u64,
        depth: u32,
        found: &mut Vec<(u64, u64)>,
        nodes: &mut usize,
    ) -> Result<(), KernelError> {
        let Some(address) = node_of(entry) else {
            // Retry, sibling and zero entries are small internal values.
            if entry != 0 && (entry & 3 != 2) {
                found.push((index, entry));
            }
            return Ok(());
        };
        let node = self.object("xa_node", address)?;
        let shift = node.number("shift")? as u32;
        *nodes += 1;
        if depth >= DEEPEST || shift >= 64 || found.len() >= MOST || *nodes > MOST_NODES {
            return Err(KernelError::Corrupt {
                what: "a radix tree",
                address,
                why: format!("depth {depth}, shift {shift}"),
            });
        }
        let slots = node.bytes("slots")?;
        for (slot, word) in slots.as_chunks::<8>().0.iter().enumerate() {
            let child = u64::from_le_bytes(*word);
            if child != 0 {
                let index = index.wrapping_add((slot as u64) << shift);
                self.descend(child, index, depth + 1, found, nodes)?;
            }
        }
        Ok(())
    }

    /// What the `struct xarray` at `address` holds: index and entry, in order.
    pub fn xarray(&self, address: u64) -> Result<Vec<(u64, u64)>, KernelError> {
        let head = self.object("xarray", address)?.number("xa_head")?;
        let mut found = Vec::new();
        self.descend(head, 0, 0, &mut found, &mut 0)?;
        Ok(found)
    }

    /// What the `struct idr` at `address` holds: id and pointer.
    pub fn idr(&self, address: u64) -> Result<Vec<(u64, u64)>, KernelError> {
        let idr = self.object("idr", address)?;
        let base = idr.number("idr_base")?;
        let entries = self.xarray(idr.at("idr_rt")?)?;
        Ok(entries
            .into_iter()
            .map(|(index, entry)| (index.wrapping_add(base), entry))
            .collect())
    }
}
