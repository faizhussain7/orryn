use std::path::Path;

#[cfg(target_os = "android")]
pub fn remove_echo(session: i32) {
    let _ = super::call::<serde_json::Value>("removeEcho", serde_json::json!({ "session": session }));
}

pub fn languages() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in preferred() {
        let code = tag.split(['-', '_']).next().unwrap_or_default().to_lowercase();
        let code = match code.as_str() {
            "in" => "id",
            "iw" => "he",
            "cmn" | "yue" => "zh",
            other => other,
        };
        if !code.is_empty() && !out.iter().any(|one| one == code) {
            out.push(code.to_string());
        }
    }
    out
}

#[cfg(target_os = "android")]
pub fn preferred() -> Vec<String> {
    super::call("languages", serde_json::json!({})).unwrap_or_default()
}

#[cfg(target_os = "macos")]
pub fn preferred() -> Vec<String> {
    objc2_foundation::NSLocale::preferredLanguages().iter().map(|tag| tag.to_string()).collect()
}

#[cfg(target_os = "windows")]
pub fn preferred() -> Vec<String> {
    windows::System::UserProfile::GlobalizationPreferences::Languages()
        .map(|list| list.into_iter().map(|tag| tag.to_string()).collect())
        .unwrap_or_default()
}

#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
pub fn preferred() -> Vec<String> {
    std::env::var("LANG").into_iter().collect()
}

#[cfg(target_os = "android")]
pub fn apps() -> Vec<String> {
    super::call("appNames", serde_json::json!({})).unwrap_or_default()
}

#[cfg(target_os = "android")]
pub fn speak(code: &str, text: &str, pace: f32, to: &Path) -> bool {
    let args = serde_json::json!({ "language": code, "text": text, "pace": pace, "path": to.display().to_string() });
    super::call("speakToFile", args).unwrap_or(false)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn names(folder: &Path, ending: &str, depth: usize, out: &mut Vec<String>) {
    for item in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = item.path();
        if path.extension().is_some_and(|end| end.eq_ignore_ascii_case(ending)) {
            out.extend(path.file_stem().map(|name| name.to_string_lossy().into_owned()));
        } else if depth > 0 && path.is_dir() {
            names(&path, ending, depth - 1, out);
        }
    }
}

#[cfg(target_os = "macos")]
pub fn apps() -> Vec<String> {
    let mut out = Vec::new();
    let mine = dirs::home_dir().map(|home| home.join("Applications"));
    let places = [
        "/Applications",
        "/System/Applications",
        "/System/Applications/Utilities",
        "/System/Library/CoreServices",
    ];
    for place in places.iter().map(|place| Path::new(place).to_path_buf()).chain(mine) {
        names(&place, "app", 0, &mut out);
    }
    out
}

#[cfg(target_os = "windows")]
pub fn apps() -> Vec<String> {
    let mut out = Vec::new();
    for root in ["ProgramData", "APPDATA"].iter().filter_map(std::env::var_os) {
        let menu = Path::new(&root).join("Microsoft\\Windows\\Start Menu\\Programs");
        names(&menu, "lnk", 3, &mut out);
    }
    out
}

#[cfg(target_os = "macos")]
pub fn speak(code: &str, text: &str, pace: f32, to: &Path) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let Ok(list) = Command::new("/usr/bin/say").args(["-v", "?"]).output() else {
        return false;
    };
    let list = String::from_utf8_lossy(&list.stdout).into_owned();
    let Some(name) = list
        .lines()
        .filter_map(|line| line.split_once('#')?.0.trim().rsplit_once(' '))
        .filter(|(_, place)| place.split('_').next() == Some(code))
        .map(|(name, _)| name.trim())
        .min_by_key(|name| name.contains('('))
    else {
        return false;
    };
    let made = Command::new("/usr/bin/say")
        .args(["-r", &format!("{:.0}", 175.0 * pace)])
        .args(["-v", name, "--file-format=WAVE", "--data-format=LEI16@22050", "-f", "-", "-o"])
        .arg(to)
        .stdin(Stdio::piped())
        .spawn();
    let Ok(mut child) = made else {
        return false;
    };
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(text.as_bytes());
    }
    child.wait().is_ok_and(|status| status.success())
}

#[cfg(target_os = "windows")]
pub fn speak(code: &str, text: &str, pace: f32, to: &Path) -> bool {
    use windows::Media::SpeechSynthesis::SpeechSynthesizer;
    use windows::Storage::Streams::DataReader;
    use windows::core::HSTRING;

    let made = || -> windows::core::Result<Option<Vec<u8>>> {
        let start = format!("{code}-");
        let voice = SpeechSynthesizer::AllVoices()?
            .into_iter()
            .find(|voice| voice.Language().is_ok_and(|l| l.to_string().starts_with(&start)));
        let Some(voice) = voice else {
            return Ok(None);
        };
        let speaker = SpeechSynthesizer::new()?;
        speaker.SetVoice(&voice)?;
        speaker.Options()?.SetSpeakingRate(f64::from(pace))?;
        let stream = speaker
            .SynthesizeTextToStreamAsync(&HSTRING::from(text))?
            .join()?;
        let size = stream.Size()? as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
        reader.LoadAsync(size)?.join()?;
        let mut bytes = vec![0; size as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(Some(bytes))
    };
    match made() {
        Ok(Some(bytes)) => std::fs::write(to, bytes).is_ok(),
        _ => false,
    }
}

#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
pub fn apps() -> Vec<String> {
    Vec::new()
}

#[cfg(not(any(target_os = "android", target_os = "macos", target_os = "windows")))]
pub fn speak(_: &str, _: &str, _: f32, _: &Path) -> bool {
    false
}
