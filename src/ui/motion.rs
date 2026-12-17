use rune::{Edge, El, Spring, SpringPair, Transition, icon};

use super::icons;
use super::theme::Pal;

const PHONE: bool = super::MOBILE;
const WINDOWS: bool = cfg!(target_os = "windows");

pub const LOOP: f32 = if PHONE { 12.0 } else { 30.0 };

pub const MOVE: Spring = if PHONE {
    Spring::new(0.42, 0.22)
} else if WINDOWS {
    Spring::new(0.28, 0.0)
} else {
    Spring::new(0.36, 0.08)
};

const ENTER: SpringPair = if PHONE {
    SpringPair::new(Spring::new(0.38, 0.1), Spring::new(0.2, 0.0))
} else if WINDOWS {
    SpringPair::new(Spring::new(0.26, 0.0), Spring::new(0.14, 0.0))
} else {
    SpringPair::new(Spring::new(0.34, 0.0), Spring::new(0.18, 0.0))
};

const ENTER_ONLY: SpringPair = SpringPair::new(ENTER.enter, Spring::NONE);

pub fn page(side: f32) -> Transition {
    let enter = if PHONE {
        Transition::offset(28.0 * side, 0.0)
    } else {
        Transition::offset(0.0, 10.0 * side)
    };
    Transition::asymmetric(enter.combined(Transition::opacity()), Transition::none())
        .springs(ENTER_ONLY)
}

pub fn arrive() -> Transition {
    Transition::offset(0.0, 14.0)
        .combined(Transition::opacity())
        .springs(ENTER)
}

pub fn step() -> Transition {
    Transition::asymmetric(
        Transition::offset(0.0, 8.0).combined(Transition::opacity()),
        Transition::none(),
    )
    .springs(ENTER_ONLY)
}

pub fn swap() -> Transition {
    Transition::scale(0.6)
        .combined(Transition::opacity())
        .springs(ENTER)
}

pub fn unfold() -> Transition {
    Transition::asymmetric(
        Transition::reveal(Edge::Top).combined(Transition::opacity()),
        Transition::opacity(),
    )
    .springs(ENTER)
}

pub fn chevron(pal: &Pal, key: &str, open: bool) -> El {
    icon(&icons::DOWN, 12.0)
        .key(format!("{key}-chevron"))
        .color(pal.muted)
        .shrink()
        .rotate(if open { std::f32::consts::PI } else { 0.0 })
        .rotate_motion(MOVE)
}
