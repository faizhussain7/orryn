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
    pub fn next(self) -> Self {
        match self {
            Self::Ask => Self::Edits,
            Self::Edits => Self::Run,
            Self::Run | Self::Full => Self::Ask,
        }
    }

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

    pub fn meaning(self) -> &'static str {
        match self {
            Self::Ask => "Ask first: you approve every command and file",
            Self::Edits => "Auto edits: new files are saved, commands still ask",
            Self::Run => {
                "Auto run: works by itself, and asks only before sending, buying or deleting"
            }
            Self::Full => "Full auto: does not ask, except before wiping a disk or a main folder",
        }
    }
}
