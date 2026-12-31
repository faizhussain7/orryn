use std::path::{Path, PathBuf};

use super::program;

#[derive(Debug, PartialEq)]
pub struct Plan {
    pub command: String,
    pub folder: PathBuf,
}

const OWN: &str = "Orryn has no checker for this kind of project. Use run_command with the command this project uses to build or test";

pub(super) fn kind(path: &Path) -> String {
    path.extension().map(|kind| kind.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn quoted(path: &Path) -> String {
    let path = path.display().to_string();
    let plain = |c: char| c.is_ascii_alphanumeric() || "/\\._-:".contains(c);
    match (path.chars().all(plain), cfg!(windows)) {
        (true, _) => path,
        (false, true) => format!("'{}'", path.replace('\'', "''")),
        (false, false) => format!("'{}'", path.replace('\'', "'\\''")),
    }
}

fn called(program: &Path) -> String {
    let name = quoted(program);
    if cfg!(windows) && name.starts_with('\'') { format!("& {name}") } else { name }
}

fn above<'a>(path: &'a Path, home: &Path, names: &[&str]) -> Option<&'a Path> {
    let start = if path.is_dir() { Some(path) } else { path.parent() };
    start?.ancestors().take_while(|folder| *folder != home).find(|folder| names.iter().any(|name| folder.join(name).exists()))
}

fn own_program(folder: &Path, home: &Path, places: &[&str], name: &str) -> Option<PathBuf> {
    let ends: &[&str] = if cfg!(windows) { &[".cmd", ".exe"] } else { &[""] };
    folder
        .ancestors()
        .take_while(|folder| *folder != home)
        .flat_map(|folder| places.iter().map(move |place| folder.join(place)))
        .flat_map(|place| ends.iter().map(move |end| place.join(format!("{name}{end}"))))
        .find(|path| path.is_file())
}

fn needed(name: &str, what: &str) -> Result<String, String> {
    program(name).map(|_| name.to_string()).ok_or_else(|| format!("{what} is not installed here, so this code cannot be checked. Say so, or ask before installing it"))
}

fn typescript(folder: &Path, home: &Path) -> Result<Plan, String> {
    let tsc = own_program(folder, home, &["node_modules/.bin"], "tsc").map(|path| called(&path));
    let tsc = tsc.or_else(|| program("tsc").map(|_| "tsc".into())).ok_or("TypeScript is not installed in this project. Its packages have to be installed first, for example with npm install")?;
    let parts = std::fs::read_to_string(folder.join("tsconfig.json")).is_ok_and(|text| text.contains("\"references\""));
    Ok(Plan { command: format!("{tsc} {}--noEmit --pretty false", if parts { "-b " } else { "" }), folder: folder.into() })
}

fn python(path: &Path, home: &Path) -> Result<Plan, String> {
    const PLACES: &[&str] = if cfg!(windows) { &[".venv/Scripts", "venv/Scripts"] } else { &[".venv/bin", "venv/bin"] };
    let near = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    let folder = above(path, home, &["pyproject.toml", "setup.py", "setup.cfg", "requirements.txt", ".git"]).unwrap_or(near);
    let found = |name: &str| own_program(near, home, PLACES, name).map(|path| called(&path)).or_else(|| program(name).map(|_| name.to_string()));
    let what = quoted(path.strip_prefix(folder).ok().filter(|inner| !inner.as_os_str().is_empty()).unwrap_or(Path::new(".")));
    let command = if let Some(pyright) = found("pyright").or_else(|| found("basedpyright")) {
        format!("{pyright} {what}")
    } else if let Some(mypy) = found("mypy") {
        format!("{mypy} {what}")
    } else if let Some(ruff) = found("ruff") {
        format!("{ruff} check --output-format concise --select E9,F {what}")
    } else {
        let python = found("python3").or_else(|| found("python")).ok_or("Python is not installed here, so this code cannot be checked")?;
        format!("{python} -m {} {what}", if path.is_dir() { "compileall -q" } else { "py_compile" })
    };
    Ok(Plan { command, folder: folder.into() })
}

fn gradle(folder: &Path) -> Result<Plan, String> {
    let android = ["build.gradle", "build.gradle.kts", "app/build.gradle", "app/build.gradle.kts"]
        .iter()
        .any(|name| std::fs::read_to_string(folder.join(name)).is_ok_and(|text| text.contains("com.android") || text.contains("android {")));
    let own = if cfg!(windows) { "gradlew.bat" } else { "gradlew" };
    if android || !folder.join(own).is_file() {
        return Err(OWN.into());
    }
    let start = if cfg!(windows) { ".\\" } else { "./" };
    Ok(Plan { command: format!("{start}{own} -q classes"), folder: folder.into() })
}

pub(super) fn plan(path: &Path, home: &Path) -> Result<Plan, String> {
    let near = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    let kind = kind(path);
    let inside = |names: &[&str]| above(path, home, names);
    let whole = |command: String, folder: &Path| Ok(Plan { command, folder: folder.into() });
    let of = |kinds: &[&str]| path.is_dir() || kinds.contains(&kind.as_str());
    let alone = |program: String, how: &str| whole(format!("{program} {how} {}", quoted(Path::new(path.file_name().unwrap_or_default()))), near);

    if of(&["rs", "toml"]) && let Some(folder) = inside(&["Cargo.toml"]) {
        return whole(format!("{} check --message-format short", needed("cargo", "Rust")?), folder);
    }
    if of(&["ts", "tsx", "mts", "cts", "js", "jsx", "vue", "svelte"]) && let Some(folder) = inside(&["tsconfig.json"]) {
        return typescript(folder, home);
    }
    if of(&["go", "mod"]) && let Some(folder) = inside(&["go.mod"]) {
        return whole(format!("{} vet ./...", needed("go", "Go")?), folder);
    }
    if of(&["swift"]) && let Some(folder) = inside(&["Package.swift"]) {
        return whole(format!("{} build --disable-sandbox", needed("swift", "Swift")?), folder);
    }
    if of(&["cs", "fs", "vb", "csproj"])
        && let Some(folder) = near.ancestors().take_while(|folder| *folder != home).find(|folder| holds_kind(folder, &["csproj", "fsproj", "vbproj", "sln"]))
    {
        return whole(format!("{} build --nologo -v quiet", needed("dotnet", "The .NET SDK")?), folder);
    }
    if of(&["java", "kt", "kts", "scala", "groovy"]) {
        if let Some(folder) = inside(&["gradlew", "gradlew.bat", "settings.gradle", "settings.gradle.kts"]) {
            return gradle(folder);
        }
        if let Some(folder) = inside(&["pom.xml"]) {
            return whole(format!("{} -q compile", needed("mvn", "Maven")?), folder);
        }
    }
    if of(&["py", "pyi"]) && (!path.is_dir() || inside(&["pyproject.toml", "setup.py", "requirements.txt"]).is_some()) {
        return python(path, home);
    }
    if path.is_dir() {
        return Err(OWN.into());
    }
    match kind.as_str() {
        "rs" => Err("This Rust file is not part of a Cargo project. Use run_command with rustc if it is one on its own".into()),
        "js" | "mjs" | "cjs" => alone(needed("node", "Node.js")?, "--check"),
        "php" => alone(needed("php", "PHP")?, "-l"),
        "rb" => alone(needed("ruby", "Ruby")?, "-c"),
        "sh" | "bash" if !cfg!(windows) => alone(needed("bash", "Bash")?, "-n"),
        "swift" => alone(needed("swiftc", "Swift")?, "-typecheck"),
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" if inside(&["CMakeLists.txt", "Makefile", "meson.build"]).is_none() => {
            let name = if ["c", "h"].contains(&kind.as_str()) { ["cc", "clang", "gcc"] } else { ["c++", "clang++", "g++"] };
            let compiler = name.iter().find(|name| program(name).is_some()).ok_or("There is no C compiler here, so this code cannot be checked")?;
            alone((*compiler).into(), "-fsyntax-only")
        }
        _ => Err(OWN.into()),
    }
}

fn holds_kind(folder: &Path, kinds: &[&str]) -> bool {
    std::fs::read_dir(folder).into_iter().flatten().flatten().any(|item| kinds.contains(&kind(&item.path()).as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    struct Home(TempDir);

    impl Home {
        fn new(files: &[(&str, &str)]) -> Self {
            let home = Self(TempDir::new());
            for (path, text) in files {
                let path = home.0.path().join(path);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
            home
        }

        fn plan(&self, path: &str) -> Result<(String, String), String> {
            let home = self.0.path();
            plan(&home.join(path), home).map(|plan| {
                let folder = plan.folder.strip_prefix(home).unwrap().to_string_lossy().replace('\\', "/");
                (plan.command.replace(&home.display().to_string(), "~"), folder)
            })
        }
    }

    #[test]
    fn a_project_is_checked_as_a_whole_with_its_own_tools() {
        let tsc = if cfg!(windows) { "tsc.cmd" } else { "tsc" };
        let home = Home::new(&[
            ("web/tsconfig.json", "{}"),
            (&format!("web/node_modules/.bin/{tsc}"), ""),
            ("web/src/a.ts", ""),
            ("both/tsconfig.json", "{ \"files\": [], \"references\": [] }"),
            (&format!("both/node_modules/.bin/{tsc}"), ""),
            ("bare/tsconfig.json", "{}"),
            ("app/build.gradle.kts", "plugins { id(\"com.android.application\") }"),
            ("app/gradlew", ""),
            ("app/Main.kt", ""),
            ("notes/a.txt", ""),
        ]);
        let (command, folder) = home.plan("web/src/a.ts").unwrap();
        assert!(command.ends_with("--noEmit --pretty false") && command.contains("node_modules") && folder == "web", "{command} {folder}");
        assert!(home.plan("both").unwrap().0.contains(" -b --noEmit"));
        assert!(program("tsc").is_some() || home.plan("bare").unwrap_err().contains("npm install"));
        assert_eq!(home.plan("app/Main.kt"), Err(OWN.into()));
        assert_eq!(home.plan("notes/a.txt"), Err(OWN.into()));
        assert_eq!(home.plan("notes"), Err(OWN.into()));
    }

    #[test]
    fn names_with_spaces_are_quoted() {
        assert_eq!(quoted(Path::new("a/b.c")), "a/b.c");
        assert!(["'my file.c'"].contains(&quoted(Path::new("my file.c")).as_str()));
        assert_eq!(quoted(Path::new("it's; rm x")), if cfg!(windows) { "'it''s; rm x'" } else { "'it'\\''s; rm x'" });
    }
}
