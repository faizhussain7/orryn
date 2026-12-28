use rune::{AnimPlayback, Color, El, Icon, Transition, el, icon};

use super::theme::Pal;

static MARK: Icon = Icon {
    name: "o-mark",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">
<path d="M3.7,15.21 L3.7,5.4 Q3.7,3.7 5.4,3.7 L18.8,3.7 Q20.3,3.7 19.35,4.65 L4.65,19.35 Q3.7,20.3 5.2,20.3 L18.6,20.3 Q20.3,20.3 20.3,18.6 L20.3,8.79" />
<path d="M7.3,11.61 L7.3,8.4 Q7.3,7.3 8.4,7.3 L11.61,7.3" />
<path d="M16.7,12.39 L16.7,15.6 Q16.7,16.7 15.6,16.7 L12.39,16.7" />
</g>"#,
};

static MARK_FLOW: Icon = Icon {
    name: "o-mark-flow",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">
<path d="M3.7,15.21 L3.7,5.4 Q3.7,3.7 5.4,3.7 L18.8,3.7 Q20.3,3.7 19.35,4.65 L4.65,19.35 Q3.7,20.3 5.2,20.3 L18.6,20.3 Q20.3,20.3 20.3,18.6 L20.3,8.79" pathLength="1" stroke-dasharray="1" stroke-dashoffset="0"><animate attributeName="stroke-dashoffset" values="0;0;-1;-2;-2" dur="2.2s" repeatCount="indefinite" calcMode="spline" keyTimes="0;0.08;0.36;0.8;1" keySplines="0 0 1 1;0.5 0 0.9 0.6;0.3 0.2 0.3 1;0 0 1 1"/></path>
<path d="M7.3,11.61 L7.3,8.4 Q7.3,7.3 8.4,7.3 L11.61,7.3" pathLength="1" stroke-dasharray="1" stroke-dashoffset="0"><animate attributeName="stroke-dashoffset" values="0;0;-1;-2;-2" dur="2.2s" repeatCount="indefinite" calcMode="spline" keyTimes="0;0.14;0.4;0.86;1" keySplines="0 0 1 1;0.5 0 0.9 0.6;0.3 0.2 0.3 1;0 0 1 1"/></path>
<path d="M16.7,12.39 L16.7,15.6 Q16.7,16.7 15.6,16.7 L12.39,16.7" pathLength="1" stroke-dasharray="1" stroke-dashoffset="0"><animate attributeName="stroke-dashoffset" values="0;0;-1;-2;-2" dur="2.2s" repeatCount="indefinite" calcMode="spline" keyTimes="0;0.14;0.4;0.86;1" keySplines="0 0 1 1;0.5 0 0.9 0.6;0.3 0.2 0.3 1;0 0 1 1"/></path>
</g>"#,
};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
static UPPER: Icon = Icon {
    name: "o-mark-upper",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">
<path d="M3.7,15.21 L3.7,5.4 Q3.7,3.7 5.4,3.7 L18.8,3.7 Q20.3,3.7 19.35,4.65 L12,12" />
<path d="M7.3,11.61 L7.3,8.4 Q7.3,7.3 8.4,7.3 L11.61,7.3" />
</g>"#,
};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
static LOWER: Icon = Icon {
    name: "o-mark-lower",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">
<path d="M12,12 L4.65,19.35 Q3.7,20.3 5.2,20.3 L18.6,20.3 Q20.3,20.3 20.3,18.6 L20.3,8.79" />
<path d="M16.7,12.39 L16.7,15.6 Q16.7,16.7 15.6,16.7 L12.39,16.7" />
</g>"#,
};

static FULL: Icon = Icon {
    name: "o-logo",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">
<path d="M3.4,16.64 L3.4,5.1 Q3.4,3.4 5.1,3.4 L19.1,3.4 Q20.6,3.4 19.65,4.35 L4.35,19.65 Q3.4,20.6 4.9,20.6 L18.9,20.6 Q20.6,20.6 20.6,18.9 L20.6,7.36" />
<path d="M6.2,13.84 L6.2,7.3 Q6.2,6.2 7.3,6.2 L13.84,6.2" />
<path d="M17.8,10.16 L17.8,16.7 Q17.8,17.8 16.7,17.8 L10.16,17.8" />
<path d="M9,11.04 L9,9.7 Q9,9 9.7,9 L11.04,9" />
<path d="M15,12.96 L15,14.3 Q15,15 14.3,15 L12.96,15" />
</g>"#,
};

static FULL_FLOW: Icon = Icon {
    name: "o-logo-flow",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">
<path d="M3.4,16.64 L3.4,5.1 Q3.4,3.4 5.1,3.4 L19.1,3.4 Q20.6,3.4 19.65,4.35 L4.35,19.65 Q3.4,20.6 4.9,20.6 L18.9,20.6 Q20.6,20.6 20.6,18.9 L20.6,7.36" pathLength="1" stroke-dasharray="1" stroke-dashoffset="0"><animate attributeName="stroke-dashoffset" values="0;0;-1;-2;-2" dur="2.2s" repeatCount="indefinite" calcMode="spline" keyTimes="0;0.08;0.36;0.8;1" keySplines="0 0 1 1;0.5 0 0.9 0.6;0.3 0.2 0.3 1;0 0 1 1"/></path>
<path d="M6.2,13.84 L6.2,7.3 Q6.2,6.2 7.3,6.2 L13.84,6.2" pathLength="1" stroke-dasharray="1" stroke-dashoffset="0"><animate attributeName="stroke-dashoffset" values="0;0;-1;-2;-2" dur="2.2s" repeatCount="indefinite" calcMode="spline" keyTimes="0;0.14;0.4;0.86;1" keySplines="0 0 1 1;0.5 0 0.9 0.6;0.3 0.2 0.3 1;0 0 1 1"/></path>
<path d="M17.8,10.16 L17.8,16.7 Q17.8,17.8 16.7,17.8 L10.16,17.8" pathLength="1" stroke-dasharray="1" stroke-dashoffset="0"><animate attributeName="stroke-dashoffset" values="0;0;-1;-2;-2" dur="2.2s" repeatCount="indefinite" calcMode="spline" keyTimes="0;0.14;0.4;0.86;1" keySplines="0 0 1 1;0.5 0 0.9 0.6;0.3 0.2 0.3 1;0 0 1 1"/></path>
<path d="M9,11.04 L9,9.7 Q9,9 9.7,9 L11.04,9" pathLength="1" stroke-dasharray="1" stroke-dashoffset="0"><animate attributeName="stroke-dashoffset" values="0;0;-1;-2;-2" dur="2.2s" repeatCount="indefinite" calcMode="spline" keyTimes="0;0.19;0.44;0.92;1" keySplines="0 0 1 1;0.5 0 0.9 0.6;0.3 0.2 0.3 1;0 0 1 1"/></path>
<path d="M15,12.96 L15,14.3 Q15,15 14.3,15 L12.96,15" pathLength="1" stroke-dasharray="1" stroke-dashoffset="0"><animate attributeName="stroke-dashoffset" values="0;0;-1;-2;-2" dur="2.2s" repeatCount="indefinite" calcMode="spline" keyTimes="0;0.19;0.44;0.92;1" keySplines="0 0 1 1;0.5 0 0.9 0.6;0.3 0.2 0.3 1;0 0 1 1"/></path>
</g>"#,
};

static FULL_TRACE: Icon = Icon {
    name: "o-logo-trace",
    view: 24.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">
<path d="M3.4,16.64 L3.4,5.1 Q3.4,3.4 5.1,3.4 L19.1,3.4 Q20.6,3.4 19.65,4.35 L4.35,19.65 Q3.4,20.6 4.9,20.6 L18.9,20.6 Q20.6,20.6 20.6,18.9 L20.6,7.36" pathLength="1" stroke-dasharray="1" stroke-dashoffset="1"><animate attributeName="stroke-dashoffset" values="1;0" begin="0s" dur="0.62s" calcMode="spline" keyTimes="0;1" keySplines="0.4 0 0.2 1" fill="freeze"/></path>
<path d="M6.2,13.84 L6.2,7.3 Q6.2,6.2 7.3,6.2 L13.84,6.2" pathLength="1" stroke-dasharray="1" stroke-dashoffset="1"><animate attributeName="stroke-dashoffset" values="1;0" begin="0.16s" dur="0.46s" calcMode="spline" keyTimes="0;1" keySplines="0.4 0 0.2 1" fill="freeze"/></path>
<path d="M17.8,10.16 L17.8,16.7 Q17.8,17.8 16.7,17.8 L10.16,17.8" pathLength="1" stroke-dasharray="1" stroke-dashoffset="1"><animate attributeName="stroke-dashoffset" values="1;0" begin="0.16s" dur="0.46s" calcMode="spline" keyTimes="0;1" keySplines="0.4 0 0.2 1" fill="freeze"/></path>
<path d="M9,11.04 L9,9.7 Q9,9 9.7,9 L11.04,9" pathLength="1" stroke-dasharray="1" stroke-dashoffset="1"><animate attributeName="stroke-dashoffset" values="1;0" begin="0.28s" dur="0.38s" calcMode="spline" keyTimes="0;1" keySplines="0.4 0 0.2 1" fill="freeze"/></path>
<path d="M15,12.96 L15,14.3 Q15,15 14.3,15 L12.96,15" pathLength="1" stroke-dasharray="1" stroke-dashoffset="1"><animate attributeName="stroke-dashoffset" values="1;0" begin="0.28s" dur="0.38s" calcMode="spline" keyTimes="0;1" keySplines="0.4 0 0.2 1" fill="freeze"/></path>
</g>"#,
};

fn framed(
    key: &str,
    size: f32,
    pal: &Pal,
    still: &'static Icon,
    live: Option<&'static Icon>,
) -> El {
    let (name, glyph) = match live {
        Some(live) => (
            "flow",
            icon(live, size)
                .icon_playback(AnimPlayback::play())
                .icon_anim_fps(super::motion::LOOP),
        ),
        None => ("still", icon(still, size)),
    };
    el().key(key).size(size, size).shrink().child(
        el().key(format!("{key}-{name}"))
            .size(size, size)
            .transition(Transition::opacity())
            .child(glyph.color(pal.accent)),
    )
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn halves(pal: &Pal, key: &str, size: f32) -> El {
    el().key(key)
        .size(size, size)
        .shrink()
        .child(icon(&UPPER, size).absolute(0.0, 0.0).color(pal.accent.alpha(0.16)))
        .child(icon(&LOWER, size).absolute(0.0, 0.0).color(pal.accent))
}

pub fn mark(pal: &Pal, key: &str, size: f32, busy: bool) -> El {
    framed(key, size, pal, &MARK, busy.then_some(&MARK_FLOW))
}

pub fn logo(pal: &Pal, key: &str, size: f32, busy: bool) -> El {
    framed(key, size, pal, &FULL, busy.then_some(&FULL_FLOW))
}

pub fn drawn(pal: &Pal, key: &str, size: f32) -> El {
    el().key(key).size(size, size).shrink().child(
        icon(&FULL_TRACE, size)
            .icon_playback(AnimPlayback::play().once().snap_on_reduced_motion(true))
            .color(pal.accent),
    )
}

const RUNE: [(f32, [&str; 11]); 4] = [
    (0.0, ["###....", "####...", "##.##..", "##..##.", "##..##.", "##.##..", "####...", "##.##..", "##..##.", "##...##", "##...##"]),
    (8.0, ["##...##", "##...##", "##...##", "##...##", "##...##", "##...##", "##...##", "##...##", "##...##", "#######", ".#####."]),
    (16.0, ["###...##", "####..##", "####..##", "####..##", "##.##.##", "##.##.##", "##.##.##", "##..####", "##..####", "##..####", "##...###"]),
    (25.0, ["######", "######", "##....", "##....", "#####.", "#####.", "##....", "##....", "##....", "######", "######"]),
];

pub fn rune_word(cell: f32, first: Color, rest: Color) -> El {
    let mut word = el().role("img").label("Rune").size(31.0 * cell, 11.0 * cell).shrink();
    for (letter, (left, rows)) in RUNE.iter().enumerate() {
        let color = if letter == 0 { first } else { rest };
        for (y, cells) in rows.iter().enumerate() {
            let mut x = 0;
            while let Some(start) = cells[x..].find('#').map(|at| at + x) {
                let end = cells[start..].find('.').map_or(cells.len(), |at| at + start);
                word = word.child(
                    el().absolute((left + start as f32) * cell, y as f32 * cell)
                        .size((end - start) as f32 * cell, cell)
                        .fill(color),
                );
                x = end;
            }
        }
    }
    word
}
