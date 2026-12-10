use rune::{El, Icon, LoopSpec, el, icon};

use super::theme::Pal;

static FULL: Icon = Icon {
    name: "o-logo",
    view: 0.0,
    body: r##"<svg viewBox="221.5 214 560 560">
<defs>
<linearGradient id="amber" x1="0" y1="0" x2="1" y2="1">
<stop offset="0%" stop-color="#F5CA7A"/>
<stop offset="55%" stop-color="#E5A446"/>
<stop offset="100%" stop-color="#D48E2E"/>
</linearGradient>
<linearGradient id="mid" x1="0" y1="1" x2="0" y2="0">
<stop offset="0%" stop-color="#E5A446" stop-opacity="1"/>
<stop offset="68%" stop-color="#E5A446" stop-opacity="0.88"/>
<stop offset="100%" stop-color="#E5A446" stop-opacity="0.06"/>
</linearGradient>
<linearGradient id="inner" x1="0" y1="1" x2="0" y2="0">
<stop offset="0%" stop-color="#E5A446" stop-opacity="0.92"/>
<stop offset="100%" stop-color="#E5A446" stop-opacity="0.58"/>
</linearGradient>
</defs>
<g fill="none" stroke-linecap="round" stroke-linejoin="round">
<path d="M 255 640 L 255 268 Q 255 236 287 236 L 732 236 Q 758 236 740 256 L 274 722 Q 256 740 282 752 L 716 752 Q 748 752 748 720 L 748 408" stroke="url(#amber)" stroke-width="42"/>
<path d="M 350 550 L 350 362 Q 350 332 380 332 L 610 332" stroke="url(#amber)" stroke-width="40"/>
<path d="M 372 658 L 622 658 Q 652 658 652 628 L 652 442" stroke="url(#mid)" stroke-width="40"/>
<path d="M 446 462 L 446 446 Q 446 426 466 426 L 528 426" stroke="url(#amber)" stroke-width="38"/>
<path d="M 476 562 L 538 562 Q 558 562 558 542 L 558 522" stroke="url(#inner)" stroke-width="38"/>
</g>
</svg>"##,
};

static INK: Icon = Icon {
    name: "o-logo-ink",
    view: 0.0,
    body: r#"<svg viewBox="221.5 214 560 560">
<g fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
<path d="M 255 640 L 255 268 Q 255 236 287 236 L 732 236 Q 758 236 740 256 L 274 722 Q 256 740 282 752 L 716 752 Q 748 752 748 720 L 748 408" stroke-width="42"/>
<path d="M 350 550 L 350 362 Q 350 332 380 332 L 610 332" stroke-width="40"/>
<path d="M 372 658 L 622 658 Q 652 658 652 628 L 652 442" stroke-width="40" opacity="0.75"/>
<path d="M 446 462 L 446 446 Q 446 426 466 426 L 528 426" stroke-width="38"/>
<path d="M 476 562 L 538 562 Q 558 562 558 542 L 558 522" stroke-width="38" opacity="0.7"/>
</g>
</svg>"#,
};

pub fn logo(pal: &Pal, key: &str, size: f32, busy: bool) -> El {
    let glyph = if pal.dark {
        icon(&FULL, size)
    } else {
        icon(&INK, size).color(pal.accent)
    };
    let mark = el().key(key).size(size, size).shrink().child(glyph);
    if busy {
        mark.looping(LoopSpec::opacity(1.1, 0.0, 0.3, 1.0))
    } else {
        mark
    }
}
