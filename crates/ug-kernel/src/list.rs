//! The kernel's linked lists, walked with a bound and without going in circles.

use std::collections::HashSet;

use crate::error::KernelError;
use crate::kernel::Kernel;
use crate::object::Object;

/// More entries than any list of a machine this size holds.
const MOST: usize = 1 << 18;

impl Kernel {
    /// The addresses of the nodes of a list, from the word at `first` on, until
    /// `end` (the head of a `list_head`, null for an `hlist_head`).
    fn nodes(&self, first: u64, end: u64) -> Result<Vec<u64>, KernelError> {
        let mut seen = HashSet::new();
        let mut nodes = Vec::new();
        let mut node = self.u64(first)?;
        while node != end {
            if nodes.len() >= MOST || !seen.insert(node) {
                return Err(KernelError::Corrupt {
                    what: "a list",
                    address: node,
                    why: format!("it does not end after {} entries", nodes.len()),
                });
            }
            nodes.push(node);
            // `next` is the first word of both kinds of node.
            node = self.u64(node)?;
        }
        Ok(nodes)
    }

    fn holders<'k>(
        &'k self,
        nodes: Vec<u64>,
        structure: &str,
        member: &str,
    ) -> Result<Vec<Object<'k>>, KernelError> {
        let offset = self
            .profile()
            .types
            .field(structure, member)
            .ok_or_else(|| KernelError::NoField(format!("{structure}.{member}")))?
            .offset;
        nodes
            .into_iter()
            .map(|node| self.object(structure, node.wrapping_sub(offset.into())))
            .collect()
    }

    /// The structures linked through `member` into the `list_head` at `head`.
    pub fn list<'k>(
        &'k self,
        head: u64,
        structure: &str,
        member: &str,
    ) -> Result<Vec<Object<'k>>, KernelError> {
        self.holders(self.nodes(head, head)?, structure, member)
    }

    /// The structures linked through `member` into the `hlist_head` at `head`.
    pub fn hash_list<'k>(
        &'k self,
        head: u64,
        structure: &str,
        member: &str,
    ) -> Result<Vec<Object<'k>>, KernelError> {
        self.holders(self.nodes(head, 0)?, structure, member)
    }
}
