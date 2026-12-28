use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub const MOST_FILES: usize = 200;
pub const LONGEST: usize = 6_000;
const MOST_TEXT: usize = 8_000_000;

pub type Paper = (String, Arc<str>);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub instructions: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<File>,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    pub id: String,
    pub name: String,
    pub text: Arc<str>,
    #[serde(default, skip_serializing_if = "plain_file")]
    pub minutes: u32,
}

fn plain_file(minutes: &u32) -> bool {
    *minutes == 0
}

impl File {
    pub fn new(name: &str, text: &str) -> Self {
        Self { id: uuid::Uuid::new_v4().to_string(), name: name.trim().to_string(), text: text.into(), minutes: 0 }
    }

    pub fn pages(&self) -> String {
        if self.minutes > 0 {
            return format!("Meeting, {} min", self.minutes);
        }
        let words = self.text.split_whitespace().count();
        match words {
            0..1_000 => format!("{words} words"),
            _ => format!("{},{:03} words", words / 1_000, words % 1_000),
        }
    }
}

impl Project {
    pub fn new(name: &str) -> Self {
        Self { id: uuid::Uuid::new_v4().to_string(), name: name.to_string(), ..Self::default() }
    }

    pub fn plain(&self) -> bool {
        self.instructions.trim().is_empty() && self.files.is_empty()
    }

    pub fn instruct(&mut self, words: &str) {
        self.instructions = words.trim().chars().take(LONGEST).collect();
    }

    pub fn add(&mut self, file: File) -> Result<(), String> {
        let others = || self.files.iter().filter(|known| known.name != file.name);
        if others().count() >= MOST_FILES {
            return Err(format!("A project holds up to {MOST_FILES} files. Remove one first"));
        }
        if others().map(|known| known.text.len()).sum::<usize>() + file.text.len() > MOST_TEXT {
            return Err("This project is full. Remove a file first".into());
        }
        match self.files.iter_mut().find(|known| known.name == file.name) {
            Some(known) => known.text = file.text,
            None => self.files.push(file),
        }
        Ok(())
    }

    pub fn absorb(&mut self, other: Self) {
        if !self.instructions.contains(other.instructions.trim()) {
            let both = [self.instructions.trim(), other.instructions.trim()];
            self.instruct(&both.into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join("\n\n"));
        }
        for file in other.files {
            if !self.files.iter().any(|known| known.name == file.name) {
                let _ = self.add(file);
            }
        }
    }

    pub fn meeting(&self, asked: &str) -> Option<Paper> {
        let file = self.files.iter().find(|file| file.minutes > 0 && crate::notes::ask(&file.name) == asked.trim())?;
        Some((file.name.clone(), file.text.clone()))
    }

    pub fn papers(&self) -> Vec<Paper> {
        self.files.iter().map(|file| (file.name.clone(), file.text.clone())).collect()
    }

    pub fn guide(&self) -> String {
        let place = format!("This chat belongs to the user's project \"{}\".", self.name);
        match self.instructions.trim() {
            "" => place,
            words => format!("{place} Follow the user's instructions for this project in every reply:\n{words}"),
        }
    }

    pub fn summary(&self) -> String {
        let files = match self.files.len() {
            0 => None,
            1 => Some("1 file".to_string()),
            some => Some(format!("{some} files")),
        };
        let told = (!self.instructions.trim().is_empty()).then(|| "Instructions".to_string());
        match (told, files) {
            (Some(told), Some(files)) => format!("{told} and {files}"),
            (Some(one), None) | (None, Some(one)) => one,
            (None, None) => String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_the_same_name_is_replaced_and_a_full_project_says_so() {
        let mut project = Project::new("Work");
        assert!(project.plain() && project.summary().is_empty());
        project.add(File::new("plan.txt", "old")).unwrap();
        project.add(File::new("plan.txt", "new")).unwrap();
        assert_eq!((project.files.len(), &*project.files[0].text), (1, "new"));
        for at in 1..MOST_FILES {
            project.add(File::new(&format!("{at}.txt"), "text")).unwrap();
        }
        assert!(project.add(File::new("one more.txt", "text")).is_err());
        assert!(project.add(File::new("plan.txt", "newer")).is_ok());
        assert!(project.add(File::new("plan.txt", &"a".repeat(MOST_TEXT + 1))).is_err());
        project.instruct("Answer in Spanish");
        assert_eq!(project.summary(), format!("Instructions and {MOST_FILES} files"));
    }

    #[test]
    fn two_projects_become_one_without_losing_anything() {
        let mut one = Project::new("Work");
        one.instruct("Be brief");
        one.add(File::new("plan.txt", "mine")).unwrap();
        let mut other = Project::new("Job");
        other.instruct("Use metric units");
        other.add(File::new("plan.txt", "theirs")).unwrap();
        other.add(File::new("team.txt", "Ana, Ravi")).unwrap();
        one.absorb(other.clone());
        one.absorb(other);
        assert_eq!(one.instructions, "Be brief\n\nUse metric units");
        assert_eq!(one.files.iter().map(|file| file.name.as_str()).collect::<Vec<_>>(), ["plan.txt", "team.txt"]);
        assert_eq!(&*one.files[0].text, "mine");
    }
}
