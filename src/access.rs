use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    #[default]
    Ask,
    Edits,
    Run,
    Full,
}

impl Access {
    pub const ALL: [Self; 4] = [Self::Ask, Self::Edits, Self::Run, Self::Full];

    pub fn works_alone(self) -> bool {
        matches!(self, Self::Run | Self::Full)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask first",
            Self::Edits => "Auto edits",
            Self::Run => "Auto run",
            Self::Full => "Full auto",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::Edits => "Edits",
            Self::Run => "Run",
            Self::Full => "Full",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::Ask => "You approve every command and file",
            Self::Edits => "New files are saved, commands still ask",
            Self::Run => "Works by itself, and asks only before sending, buying or deleting",
            Self::Full => "Does not ask, except before wiping a disk or a main folder",
        }
    }
}
