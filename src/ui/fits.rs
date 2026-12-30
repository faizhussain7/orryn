use rune::{App as Window, Env, Runtime};

use super::scenes::{SHOWCASE, showcase};
use super::{App, sample_app, spec_from};

const SIZES: [(f32, f32); 3] = [(360.0, 800.0), (480.0, 800.0), (900.0, 800.0)];
const SLACK: f32 = 1.0;

fn settled(at: usize, size: (f32, f32)) -> Runtime<App> {
    let mut screen = Window::new(spec_from(sample_app)).headless_runtime(size, Env::new(true, 1.0));
    screen.update(|app, _| showcase(app, at));
    for step in 0..12 {
        screen.frame(f64::from(step) * 0.25);
    }
    screen
}

fn outside(screen: &Runtime<App>) -> Vec<String> {
    let all = screen.elements();
    let mut found = Vec::new();
    for one in all.iter().filter(|one| !one.exiting && one.opacity > 0.0) {
        let Some(text) = one.text.as_ref().filter(|text| !text.trim().is_empty()) else {
            continue;
        };
        let wide = if one.truncate { one.rect[2] } else { one.text_size.map_or(one.rect[2], |size| size[0].max(one.rect[2])) };
        let end = one.rect[0] + wide;
        let mut above = one.parent;
        while let Some(holder) = above.and_then(|at| all.get(at)) {
            if holder.scroll_axes[0] {
                break;
            }
            let edge = holder.rect[0] + holder.rect[2];
            if end > edge + SLACK {
                found.push(format!("{text:?} ends {:.0} past {}", end - edge, holder.path));
                break;
            }
            above = holder.parent;
        }
    }
    found
}

#[test]
fn no_words_of_a_card_run_past_its_edge_at_any_width() {
    let mut wrong = Vec::new();
    for (at, (ask, _)) in SHOWCASE.iter().enumerate() {
        for size in SIZES {
            for past in outside(&settled(at, size)) {
                wrong.push(format!("{ask} at {}: {past}", size.0));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
