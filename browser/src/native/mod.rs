#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{Native, copy};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{Native, copy};
