//! What would make the tool lie: a page from the wrong machine, a page from the
//! wrong address, or a count of bytes that is not what was read.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use ug_mem::{
    ForkSource, GuestPhys, MemError, Memory, PAGE, PageSource, Parent, PhysMap, Run, RunSet,
};

/// A machine whose every page starts with one byte, with an own layer.
struct Fake {
    pages: Mutex<Vec<u8>>,
    own: Mutex<Vec<Run>>,
    fetched: Arc<AtomicU64>,
}

impl Fake {
    fn new(fill: &[u8], own: &[u64]) -> (Self, Arc<AtomicU64>) {
        let fetched = Arc::new(AtomicU64::new(0));
        let own = own
            .iter()
            .map(|p| Run {
                start: p * PAGE,
                len: PAGE,
            })
            .collect();
        let fake = Self {
            pages: Mutex::new(fill.to_vec()),
            own: Mutex::new(own),
            fetched: fetched.clone(),
        };
        (fake, fetched)
    }
}

impl PageSource for Fake {
    fn size(&self) -> u64 {
        self.pages.lock().unwrap().len() as u64 * PAGE
    }
    fn fetch(&self, gpa: u64, into: &mut [u8]) -> Result<(), MemError> {
        let pages = self.pages.lock().unwrap();
        for (index, out) in into.chunks_mut(PAGE as usize).enumerate() {
            out.fill(pages[(gpa / PAGE) as usize + index]);
        }
        self.fetched.fetch_add(into.len() as u64, Ordering::Relaxed);
        Ok(())
    }
    fn written(&self) -> Result<Vec<Run>, MemError> {
        Ok(self.own.lock().unwrap().clone())
    }
}

fn first_bytes(memory: &dyn GuestPhys) -> Vec<u8> {
    let mut all = vec![0; memory.size() as usize];
    memory.read(0, &mut all).unwrap();
    all.chunks(PAGE as usize).map(|p| p[0]).collect()
}

#[test]
fn a_fork_shows_its_own_writes_and_takes_the_rest_from_its_parent() {
    let parent = Parent::new();
    let mut fill = vec![7; 64];
    fill[3] = 1;
    let (first, _) = Fake::new(&fill, &[3]);
    let first = Memory::new(ForkSource::new(first, parent.clone()).unwrap());
    assert_eq!(first_bytes(&first), fill);
    first.refresh().unwrap();

    let mut fill = vec![7; 64];
    fill[9] = 2;
    let (second, fetched) = Fake::new(&fill, &[9]);
    let second = Memory::new(ForkSource::new(second, parent.clone()).unwrap());
    assert_eq!(first_bytes(&second), fill);
    // Page 9 is its own, page 3 is the sibling's own and was never shared.
    assert_eq!(fetched.load(Ordering::Relaxed), 2 * PAGE);
}

#[test]
fn a_page_written_while_it_was_read_is_not_shared() {
    let parent = Parent::new();
    let (fork, _) = Fake::new(&[5; 4], &[]);
    let source = ForkSource::new(fork, parent.clone()).unwrap();
    let mut page = vec![0; PAGE as usize];
    source.fetch(PAGE, &mut page).unwrap();
    assert_eq!(parent.stats().pages_held, 0);
    source.refresh().unwrap();
    assert_eq!(parent.stats().pages_held, 1);
}

#[test]
fn a_read_across_pages_gets_the_right_bytes_and_stays_inside() {
    let (fake, _) = Fake::new(&(0..40).collect::<Vec<u8>>(), &[]);
    let memory = Memory::new(fake);
    let mut across = [0; 4];
    memory.read(2 * PAGE - 2, &mut across).unwrap();
    assert_eq!(across, [1, 1, 2, 2]);
    let mut long = vec![0; 30 * PAGE as usize];
    memory.read(PAGE + 1, &mut long).unwrap();
    assert_eq!(long[0], 1);
    assert_eq!(long[long.len() - 1], 31);
    assert!(memory.read(40 * PAGE - 1, &mut [0; 2]).is_err());
}

#[test]
fn memory_past_three_gib_continues_at_four() {
    let map = PhysMap::x86(4 << 30);
    assert_eq!(map.top(), 5 << 30);
    assert_eq!(map.parts(3 << 30, PAGE).count(), 0);
    let high = map.parts(4 << 30, PAGE).next().unwrap();
    assert_eq!(high.offset, 3 << 30);
    let run = Run {
        start: (3 << 30) - PAGE,
        len: 2 * PAGE,
    };
    let split = map.to_gpa([run]);
    assert_eq!(split[1].start, 4 << 30);
    assert_eq!(RunSet::new(split).bytes(), 2 * PAGE);
}
