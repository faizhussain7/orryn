const ACTIVITY: &str = include_str!("../../android/gradle/app/src/main/java/com/mfhapps/orryn/OrrynActivity.java");
const PAGE: &str = include_str!("../../android/gradle/app/src/main/java/com/mfhapps/orryn/OrrynWeb.java");
const APP: &str = include_str!("../ui/mod.rs");

fn after<'a>(code: &'a str, head: &str) -> &'a str {
    let from = &code[code.find(head).unwrap_or_else(|| panic!("{head} is gone"))..];
    &from[..from.find("\n    }").unwrap()]
}

#[test]
fn the_phone_draws_and_feels_touches_at_the_same_text_size() {
    assert!(after(ACTIVITY, "public Resources getResources()").contains("fitted"));
    let change = after(ACTIVITY, "void fitText()");
    assert!(change.contains("surfaceChanged") && change.contains("requestApplyInsets"), "{change}");
    assert!(after(ACTIVITY, "public void onConfigurationChanged").contains("fitText()"));
    assert!(after(PAGE, "private static void arrange()").contains("web.getResources().getDisplayMetrics().density"));

    let phone = after(APP, "#[cfg(target_os = \"android\")]\n    fn zoom");
    assert!(phone.contains("text_size(") && !phone.contains("cx.zoom("), "{phone}");
    let elsewhere = after(APP, "#[cfg(not(target_os = \"android\"))]\n    fn zoom");
    assert_eq!(APP.matches("cx.zoom(").count(), elsewhere.matches("cx.zoom(").count());
}
