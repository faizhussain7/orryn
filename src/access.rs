use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    #[default]
    Ask,
    Edits,
    Run,
}

impl Access {
    pub fn next(self) -> Self {
        match self {
            Self::Ask => Self::Edits,
            Self::Edits => Self::Run,
            Self::Run => Self::Ask,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask first",
            Self::Edits => "Auto edits",
            Self::Run => "Auto run",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::Edits => "Edits",
            Self::Run => "Run",
        }
    }

    pub fn meaning(self) -> &'static str {
        match self {
            Self::Ask => "Ask first: you approve every command and file",
            Self::Edits => "Auto edits: new files are saved, commands still ask",
            Self::Run => "Auto run: works by itself, and still asks before risky steps",
        }
    }
}
