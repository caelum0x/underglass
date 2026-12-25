use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;

use ug_kernel::{Kernel, KernelError};
use ug_mem::{DumpSource, GuestPhys, Memory};
use ug_profile::Profile;

use crate::error::SessionError;
use crate::target::Target;

/// The profiles at hand. Those given come before those built in.
pub struct Session {
    profiles: Vec<Arc<Profile>>,
}

impl Session {
    pub fn new(files: &[PathBuf]) -> Result<Self, SessionError> {
        let mut profiles = Vec::new();
        for path in files {
            let file = File::open(path).map_err(|source| SessionError::File {
                path: path.display().to_string(),
                source,
            })?;
            profiles.push(Arc::new(Profile::load(file)?));
        }
        profiles.extend(ug_profile::builtin()?.into_iter().map(Arc::new));
        Ok(Self { profiles })
    }

    pub fn profiles(&self) -> &[Arc<Profile>] {
        &self.profiles
    }

    /// The kernel in `memory`, by the first profile that fits it.
    pub fn attach(&self, memory: Arc<dyn GuestPhys>) -> Result<Kernel, SessionError> {
        let mut first = None;
        for profile in &self.profiles {
            match Kernel::locate(memory.clone(), profile.clone()) {
                Ok(kernel) => return Ok(kernel),
                // Another profile may fit; a memory that cannot be read will not.
                Err(error @ KernelError::Memory(_)) => return Err(error.into()),
                Err(error) => first = first.or(Some(error)),
            }
        }
        Err(first.map_or(SessionError::NoProfile, Into::into))
    }

    pub fn open(&self, target: &Target) -> Result<Arc<dyn GuestPhys>, SessionError> {
        match target {
            Target::Dump(path) => Ok(Arc::new(Memory::new(DumpSource::open(path)?))),
            Target::Machine(name) => self.machine(name),
        }
    }

    pub fn kernel(&self, target: &Target) -> Result<Kernel, SessionError> {
        self.attach(self.open(target)?)
    }

    #[cfg(target_os = "linux")]
    fn machine(&self, wanted: &str) -> Result<Arc<dyn GuestPhys>, SessionError> {
        use ug_mem::virtax::{RegionSource, regions};
        use ug_mem::{MemError, pick};

        let control = Arc::new(ug_abi::Control::open()?);
        let all = regions(&control)?;
        let open = |region| -> Result<Arc<dyn GuestPhys>, SessionError> {
            let source = RegionSource::open(control.clone(), region)?;
            Ok(Arc::new(Memory::new(source)))
        };
        match pick(&all, wanted) {
            Ok(region) => open(region),
            // The module knows ids; a person knows the name the machine has inside.
            Err(unknown @ MemError::NoSuchMachine(_)) => {
                for region in &all {
                    let memory = open(region)?;
                    let named = self.attach(memory.clone()).ok().and_then(|kernel| {
                        ug_kernel::identity(&kernel)
                            .ok()
                            .map(|i| i.hostname == wanted)
                    });
                    if named == Some(true) {
                        return Ok(memory);
                    }
                }
                Err(unknown.into())
            }
            Err(other) => Err(other.into()),
        }
    }

    #[cfg(not(target_os = "linux"))]
    fn machine(&self, wanted: &str) -> Result<Arc<dyn GuestPhys>, SessionError> {
        Err(SessionError::NeedsWorker(wanted.to_owned()))
    }
}
