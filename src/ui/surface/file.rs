use rune::{Color, El, col, el, icon, row};
use rune_kit::Skeleton;

use super::super::bits::{flips, fold};
use super::super::glimpse::Seen;
use super::super::icons;
use super::super::motion::unfold;
use super::super::theme::{Kind as Look, Pal, label, marked, strong};
use super::Scene;
use super::blocks::{act, letters};
use crate::genui::GenUiAction;
use crate::place::{self, Place};
use crate::surface::Node;

const WORDS: f32 = 13.0;
const SPACE: f32 = 12.0;

fn mark(pal: &Pal, folder: bool, size: f32) -> El {
    row()
        .size(size, size)
        .radius(size * 0.3)
        .center()
        .fill(pal.accent_soft)
        .child(icon(if folder { &icons::FOLDER } else { &icons::FILE }, size * 0.5).color(pal.accent))
}

fn named(pal: &Pal, place: &Place, note: &str) -> El {
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(3.0)
        .child(strong(place.name.clone(), 15.0, pal.text).w_full().wrap_anywhere());
    if !note.is_empty() {
        words = words.child(label(note, 14.0, pal.secondary).w_full().wrap_anywhere());
    }
    if !place.within.is_empty() {
        words = words.child(label(place.within.clone(), 13.0, pal.muted).w_full().wrap_anywhere());
    }
    words
}

pub fn found(pal: &Pal, path: &str, note: &str) -> El {
    let place = place::named(path);
    row()
        .gap(10.0)
        .center_y()
        .child(mark(pal, place.folder, 32.0))
        .child(named(pal, &place, note))
}

pub fn fact(pal: &Pal, name: &str, value: &str, color: Color, width: f32) -> El {
    let title = label(name, 12.5, pal.muted);
    if let Some(place) = place::of(value) {
        let line = row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(mark(pal, place.folder, 32.0))
            .child(named(pal, &place, ""));
        return col().gap(6.0).child(title.w_full().wrap_anywhere()).child(line);
    }
    let words = label(value, WORDS, color).wrap_anywhere();
    if (letters(name) + letters(value)) * WORDS + SPACE > width {
        col().gap(3.0).child(title.w_full().wrap_anywhere()).child(words.w_full())
    } else {
        row().gap(SPACE).child(title.grow(1.0)).child(words.shrink())
    }
}

const PAGE: [f32; 2] = [84.0, 106.0];

impl Scene<'_> {
    fn first_page(&self, path: &str, place: &Place, here: bool, key: &str) -> El {
        let pal = self.pal;
        let seen = (here && !place.folder).then(|| self.app.page_of(path));
        let [width, height] = PAGE;
        let page = match seen {
            Some(None) => return Skeleton::new().width(width).height(height).build(self.kit).shrink(),
            Some(Some(seen)) => match seen.as_ref() {
                Seen::Page(bytes) => self.app.picture(&format!("page:{path}"), bytes),
                _ => None,
            },
            None => None,
        };
        let Some((image, [wide, high])) = page.as_ref().and_then(|image| image.size().map(|size| (image, size))) else {
            return mark(pal, place.folder, 44.0).shrink();
        };
        let scale = (width / wide.max(1) as f32).max(height / high.max(1) as f32);
        let (w, h) = (wide as f32 * scale, high as f32 * scale);
        let across = ((width - w) / 2.0).min(0.0);
        row()
            .key(format!("{key}-page"))
            .size(width, height)
            .shrink()
            .clip_rounded(10.0)
            .transition(rune::Transition::opacity())
            .child(el().absolute(across, 0.0).size(w, h).pixels(image.pixels()))
    }

    pub(super) fn details(&self, node: &Node, key: &str, width: f32) -> El {
        let id = format!("{key}-open");
        let open = self.app.checked.contains(&id);
        let title = self.text(node.arg(0));
        let head = flips(fold(self.pal, id.clone(), if title.is_empty() { "Details".to_string() } else { title }, open), id);
        let inside = open.then(|| self.facts(node, key, width).transition(unfold()));
        col().key(format!("{key}-fold")).w_full().child(head).children(inside)
    }

    pub(super) fn file(&self, node: &Node, key: &str) -> El {
        let pal = self.pal;
        let path = self.text(node.arg(0));
        if path.trim().is_empty() {
            return col().key(key);
        }
        let mut place = place::named(&path);
        let on = self.text(&node.on);
        let here = on.is_empty() && !place::elsewhere(&path);
        if !on.is_empty() {
            place.within = if place.within.is_empty() { format!("On {on}") } else { format!("On {on}, {}", place.within) };
        }
        let mine = crate::personal::papers::kept(&path);
        let small = |name: &str, glyph, words: &str, look| marked(pal, format!("{key}-{name}"), glyph, words, look).label(format!("{words}: {}", place.name)).shrink();
        let open = act(small("open", if place.folder { &icons::FOLDER } else { &icons::FILE }, "Open", Look::Primary), GenUiAction::OpenFile { path: path.clone(), on });
        let mut actions = row().w_full().gap(super::GAP).flex_wrap().child(open);
        #[cfg(any(target_os = "android", target_os = "ios"))]
        if here && !mine && !place.folder {
            actions = actions.child(act(small("send", &icons::SHARE, "Send", Look::Secondary), GenUiAction::SendFile(path.clone())));
        }
        if here && !mine && !place.folder {
            actions = actions.child(act(small("folder", &icons::FOLDER, "Folder", Look::Secondary), GenUiAction::OpenFolder(path.clone())));
        }
        if here && crate::personal::papers::scan(&path) {
            actions = actions.child(act(small("keep", &icons::SAVE, "Save to My documents", Look::Ghost), GenUiAction::KeepFile { path: path.clone() }));
        }
        let head = row()
            .w_full()
            .gap(14.0)
            .items_start()
            .child(self.first_page(&path, &place, here, key))
            .child(named(pal, &place, &self.text(node.arg(1))));
        self.framed(key, col().key(key).w_full().gap(14.0).child(head).child(actions))
    }
}
