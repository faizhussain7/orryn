use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Handle, RepoFacts, download_file, safe_filename};
use crate::agent::Wake;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EyesFile {
    pub file: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Eyes {
    Unknown,
    Blind,
    Wanted(EyesFile),
    Getting(f32),
    Failed(String),
    Ready,
}

struct Job {
    handle: Handle,
    size: u64,
    failed: Option<String>,
}

#[derive(Clone, Default)]
pub struct Sight {
    jobs: Arc<Mutex<HashMap<String, Job>>>,
    changed: Arc<AtomicBool>,
}

pub fn is_eyes(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    lower.contains("mmproj") && lower.ends_with(".gguf")
}

fn weight(file: &str) -> usize {
    let lower = file.to_ascii_lowercase();
    ["q8_0", "bf16", "f16"]
        .iter()
        .position(|kind| lower.contains(kind))
        .map_or(3, |at| [0, 2, 1][at])
}

pub fn pick(siblings: &Value) -> Option<EyesFile> {
    let mut found: Vec<EyesFile> = siblings
        .as_array()?
        .iter()
        .filter_map(|one| {
            let file = one["rfilename"].as_str().filter(|file| is_eyes(file))?;
            Some(EyesFile { file: file.into(), size: one["size"].as_u64()? })
        })
        .collect();
    found.sort_by_key(|one| (weight(&one.file), one.size));
    found.into_iter().next()
}

fn root() -> PathBuf {
    crate::paths::models_dir().join("eyes")
}

fn folder(repo: &str) -> PathBuf {
    root().join(safe_filename(&repo.replace('/', "__")))
}

pub fn here(repo: &str) -> Option<PathBuf> {
    std::fs::read_dir(folder(repo))
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|end| end == "gguf"))
}

pub fn remove(repo: &str) -> u64 {
    let folder = folder(repo);
    let size = weigh(&folder);
    let _ = std::fs::remove_dir_all(folder);
    size
}

fn weigh(folder: &std::path::Path) -> u64 {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.metadata().ok())
        .map(|meta| meta.len())
        .sum()
}

pub fn kept() -> u64 {
    std::fs::read_dir(root())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| weigh(&entry.path()))
        .sum()
}

impl Sight {
    pub fn now(&self, repo: &str, facts: Option<&RepoFacts>) -> Eyes {
        if let Some(job) = self.jobs.lock().get(repo) {
            return match &job.failed {
                Some(problem) => Eyes::Failed(problem.clone()),
                None => {
                    let got = job.handle.downloaded.load(Ordering::Relaxed);
                    Eyes::Getting((got as f32 / job.size.max(1) as f32).min(1.0))
                }
            };
        }
        if here(repo).is_some() {
            return Eyes::Ready;
        }
        match facts {
            None if repo.contains('/') => Eyes::Unknown,
            None => Eyes::Blind,
            Some(facts) => facts.eyes.clone().map_or(Eyes::Blind, Eyes::Wanted),
        }
    }

    pub fn get(&self, repo: &str, eyes: &EyesFile, wake: Wake) {
        let handle = Handle::default();
        {
            let mut jobs = self.jobs.lock();
            if jobs.get(repo).is_some_and(|job| job.failed.is_none()) {
                return;
            }
            jobs.insert(repo.into(), Job { handle: handle.clone(), size: eyes.size, failed: None });
        }
        let (sight, repo, file) = (self.clone(), repo.to_string(), eyes.file.clone());
        std::thread::spawn(move || {
            let folder = folder(&repo);
            let url = super::catalog::resolve_url(&repo, &file);
            let end = std::fs::create_dir_all(&folder)
                .map_err(|e| e.to_string())
                .and_then(|()| download_file(&url, &folder.join(safe_filename(&file)), &handle));
            {
                let mut jobs = sight.jobs.lock();
                match end {
                    Err(problem) if problem != "Cancelled" => {
                        if let Some(job) = jobs.get_mut(&repo) {
                            job.failed = Some(problem);
                        }
                    }
                    _ => {
                        jobs.remove(&repo);
                    }
                }
            }
            sight.changed.store(true, Ordering::Release);
            wake();
        });
    }

    pub fn stop(&self, repo: &str) {
        let mut jobs = self.jobs.lock();
        match jobs.get(repo) {
            Some(job) if job.failed.is_none() => job.handle.stop.store(true, Ordering::Relaxed),
            _ => {
                jobs.remove(repo);
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.jobs.lock().values().any(|job| job.failed.is_none())
    }

    pub fn changed(&self) -> bool {
        self.changed.swap(false, Ordering::AcqRel)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_lightest_good_file_is_picked() {
        let list = json!([
            { "rfilename": "model-Q4_K_M.gguf", "size": 900 },
            { "rfilename": "mmproj-model-f32.gguf", "size": 400 },
            { "rfilename": "mmproj-model-BF16.gguf", "size": 200 },
            { "rfilename": "mmproj-model-F16.gguf", "size": 200 },
            { "rfilename": "mmproj-model-Q8_0.gguf", "size": 108 },
            { "rfilename": "mmproj-notes.txt", "size": 1 },
        ]);
        assert_eq!(pick(&list), Some(EyesFile { file: "mmproj-model-Q8_0.gguf".into(), size: 108 }));
        let fewer = json!([list[1], list[2], list[3]]);
        assert_eq!(pick(&fewer).unwrap().file, "mmproj-model-F16.gguf");
        assert_eq!(pick(&json!([list[0], list[5]])), None);
    }

    #[test]
    fn a_model_is_only_called_blind_when_that_is_known() {
        let sight = Sight::default();
        assert_eq!(sight.now("maker/never-seen", None), Eyes::Unknown);
        assert_eq!(sight.now("maker/never-seen", Some(&RepoFacts::default())), Eyes::Blind);
        assert_eq!(sight.now("on this device", None), Eyes::Blind);
        let eyes = EyesFile { file: "mmproj.gguf".into(), size: 5 };
        let facts = RepoFacts { eyes: Some(eyes.clone()), ..RepoFacts::default() };
        assert_eq!(sight.now("maker/never-seen", Some(&facts)), Eyes::Wanted(eyes));
    }
}
