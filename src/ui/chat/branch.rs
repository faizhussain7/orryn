use super::*;

pub const NAME: &str = "Continue in a new chat";

pub fn mark(app: &App, pal: &Pal, after: u64, width: f32) -> Option<El> {
    let (_, first) = app.chat.parting().filter(|(id, _)| *id == after)?;
    let title = app.state.read().sessions.iter().find(|session| session.id == first.chat).map(|session| session.title.clone());
    let line = || el().h(1.0).grow(1.0).min_w(12.0).fill(pal.border);
    let words = title.as_ref().unwrap_or(&first.title);
    let mut from = row()
        .key("first")
        .max_w(width - 48.0)
        .h(32.0)
        .px(12.0)
        .gap(8.0)
        .radius(16.0)
        .center_y()
        .child(icon(&icons::BRANCH, 15.0).color(pal.muted).shrink())
        .child(label(format!("New direction from “{words}”"), 12.5, pal.muted).truncate().min_w(0.0));
    if title.is_some() {
        let chat = first.chat.clone();
        from = from
            .role("button")
            .label(format!("Open the first chat, {words}"))
            .focusable(true)
            .hover(pal.raised)
            .on_press(move |app: &mut App, tx: &mut Tx| app.open_session(&chat, tx));
    }
    Some(row().key("parted").w_full().gap(8.0).center_y().shrink().child(line()).child(from).child(line()))
}
