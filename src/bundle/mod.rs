mod read;
#[cfg(test)]
mod tests;
mod write;

use std::collections::BTreeMap;

pub use read::{Reader, read};
pub use write::{keyless, pack};

use crate::mcp::Server;
use crate::routines::{Routine, Start};
use crate::skills::Draft;
use crate::skills::limits::Limits;

const MANIFEST: &str = ".claude-plugin/plugin.json";
pub const SERVICES: &str = ".mcp.json";
const OWN: &str = "orryn.json";
pub const TOP: [&str; 3] = [MANIFEST, SERVICES, OWN];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bundle {
    pub name: String,
    pub about: String,
    pub maker: String,
    pub source: String,
    pub skills: Vec<Draft>,
    pub services: Vec<Server>,
    pub routines: Vec<Routine>,
    pub limits: BTreeMap<String, Limits>,
    pub notes: Vec<String>,
}

pub fn movable(routine: &Routine) -> bool {
    match routine.start {
        Start::Time => routine.at.is_some(),
        Start::Every(_) => true,
        _ => false,
    }
}

impl Bundle {
    pub fn count(&self) -> usize {
        self.skills.len() + self.services.len() + self.routines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.count() == 0
    }

    pub fn holds(&self) -> String {
        let told = |count: usize, one: &str| match count {
            0 => None,
            1 => Some(format!("1 {one}")),
            many => Some(format!("{many} {one}s")),
        };
        let all = [told(self.skills.len(), "skill"), told(self.services.len(), "service"), told(self.routines.len(), "routine")];
        all.into_iter().flatten().collect::<Vec<_>>().join(", ")
    }
}
