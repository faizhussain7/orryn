use crate::tools::pct_encode;

pub const EMAIL: &str = "mfaizhussain7@gmail.com";
pub const UPI_ID: &str = "faizhussain7@sbi";
pub const UPI_NUMBER: &str = "8688848217";

const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PAYPAL_LINK: &str = "https://www.paypal.com/qrcodes/p2pqrc/CR7X8Q3Z78SU6";
const ISSUES: &str = "https://github.com/faizhussain7/orryn/issues";

fn platform() -> &'static str {
    match std::env::consts::OS {
        "android" => "Android",
        "macos" => "macOS",
        "windows" => "Windows",
        other => other,
    }
}

pub fn report_on_github(device: &str) -> bool {
    open(&format!(
        "{ISSUES}/new?template=bug.yml&version={VERSION}&platform={}&device={}",
        platform(),
        pct_encode(device)
    ))
}

pub fn browse_issues() -> bool {
    open(ISSUES)
}

pub fn report_by_email(device: &str) -> bool {
    let subject = format!("Orryn {VERSION} on {}: problem", platform());
    let body = format!(
        "What happened:\n\n\nWhat I did before it happened:\n\n\nOrryn {VERSION}, {}\n{device}\n",
        platform()
    );
    open(&format!(
        "mailto:{EMAIL}?subject={}&body={}",
        pct_encode(&subject),
        pct_encode(&body)
    ))
}

pub fn pay_with_upi() -> bool {
    open(&format!(
        "upi://pay?pa={UPI_ID}&pn=Mohammed%20Faiz%20Hussain&tn=Orryn&cu=INR"
    ))
}

pub fn open_paypal() -> bool {
    open(PAYPAL_LINK)
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn open(url: &str) -> bool {
    crate::platform::intents::open_outside(url)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn open(url: &str) -> bool {
    open::that_detached(url).is_ok()
}
