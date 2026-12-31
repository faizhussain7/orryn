use rune::Icon;

macro_rules! icon {
    ($name:ident, $id:literal, $body:literal) => {
        pub static $name: Icon = Icon {
            name: $id,
            view: 24.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        };
    };
}

icon!(LAPTOP, "o-laptop", r#"<rect x="5" y="5" width="14" height="10" rx="1.8"/><path d="M2.8 19h18.4"/>"#);
icon!(PHONE, "o-phone", r#"<rect x="7" y="2.8" width="10" height="18.4" rx="2.4"/><path d="M10.8 18.2h2.4"/>"#);
icon!(CHAT, "o-chat", r#"<path d="M4 5h16v11H10l-4 4v-4H4z"/>"#);
icon!(
    MODELS,
    "o-models",
    r#"<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/>"#
);
icon!(
    MEMORY,
    "o-memory",
    r#"<rect x="5" y="10" width="14" height="10" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3"/>"#
);
icon!(
    SETTINGS,
    "o-settings",
    r#"<path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle cx="16" cy="7" r="2"/><circle cx="8" cy="17" r="2"/>"#
);
icon!(
    CHAT_ON,
    "o-chat-on",
    r#"<path fill="currentColor" d="M4 5h16v11H10l-4 4v-4H4z"/>"#
);
icon!(
    MODELS_ON,
    "o-models-on",
    r#"<path fill="currentColor" d="M12 3l8 4.5-8 4.5-8-4.5z"/><path fill="currentColor" fill-opacity="0.45" d="M4 7.5l8 4.5v9l-8-4.5zM20 7.5l-8 4.5v9l8-4.5z"/>"#
);
icon!(
    MEMORY_ON,
    "o-memory-on",
    r#"<rect fill="currentColor" x="5" y="10" width="14" height="10" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3"/>"#
);
icon!(
    SETTINGS_ON,
    "o-settings-on",
    r#"<path d="M4 7h10M18 7h2M4 17h2M10 17h10"/><circle fill="currentColor" cx="16" cy="7" r="2.8"/><circle fill="currentColor" cx="8" cy="17" r="2.8"/>"#
);
icon!(
    SIDEBAR,
    "o-sidebar",
    r#"<rect x="4" y="5" width="16" height="14" rx="3"/><path d="M10 5v14"/>"#
);
icon!(SEND, "o-send", r#"<path d="M12 19V5M6 11l6-6 6 6"/>"#);
icon!(
    STOP_FULL,
    "o-stop-full",
    r#"<rect x="6.500" y="6.500" width="11" height="11" rx="2" fill="currentColor"/>"#
);
icon!(
    MIC,
    "o-mic",
    r#"<rect x="9" y="3.500" width="6" height="11" rx="3"/><path d="M5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3"/>"#
);
icon!(
    MIC_OFF,
    "o-mic-off",
    r#"<path d="M9 9.500V11.500a3 3 0 0 0 4.500 2.600M15 11V6.500a3 3 0 0 0-5.700-1.300M5.500 11.500a6.500 6.500 0 0 0 10 5.500M18.500 11.500a6.500 6.500 0 0 1-.7 2.900M12 18v3M4 4l16 16"/>"#
);
icon!(
    KEYBOARD,
    "o-keyboard",
    r#"<rect x="3" y="6" width="18" height="12" rx="2.500"/><path d="M7 10h.01M10.300 10h.01M13.700 10h.01M17 10h.01M8.500 14h7"/>"#
);
icon!(NOTES, "o-notes", r#"<path d="M4 6h12M4 11h8M4 16h5M20 10l-7.500 7.500-3 .700.700-3L17.700 7.700z"/>"#);
icon!(PLUS, "o-plus", r#"<path d="M12 5v14M5 12h14"/>"#);
icon!(
    HISTORY,
    "o-history",
    r#"<path d="M4 12a8 8 0 1 0 2.4-5.7L4 8.5M4 4v4.500h4.500"/><path d="M12 8v4l3 2"/>"#
);
icon!(
    TRASH,
    "o-trash",
    r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>"#
);
icon!(
    COPY,
    "o-copy",
    r#"<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M15 9V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v9a1 1 0 0 0 1 1h4"/>"#
);
icon!(
    RETRY,
    "o-retry",
    r#"<path d="M20 12a8 8 0 1 1-2.400-5.700L20 8.500M20 4v4.500h-4.500"/>"#
);
icon!(EDIT, "o-edit", r#"<path d="M14 5l5 5L9 20H4v-5z"/>"#);
icon!(
    CHECK,
    "o-check",
    r#"<path d="M5 12.500l4.500 4.500L19 7"/>"#
);
icon!(DOWN, "o-down", r#"<path d="M7 10l5 5 5-5"/>"#);
icon!(
    WEB,
    "o-web",
    r#"<circle cx="12" cy="12" r="8.500"/><path d="M3.5 12h17M12 3.500c3 3 3 14 0 17M12 3.500c-3 3-3 14 0 17"/>"#
);
icon!(
    TOOL,
    "o-tool",
    r#"<path d="M14 7a4 4 0 0 0 5 5l-8.500 8.500a2.100 2.100 0 0 1-3-3L16 9a4 4 0 0 1-2-2zM14 7a4 4 0 0 1 4-4l-2 3 2 2 3-2a4 4 0 0 1-2 6"/>"#
);
icon!(
    SPARK,
    "o-spark",
    r#"<path d="M12 3l1.800 5.200L19 10l-5.200 1.800L12 17l-1.800-5.200L5 10l5.200-1.800z"/>"#
);
icon!(
    SEARCH,
    "o-search",
    r#"<circle cx="11" cy="11" r="6.500"/><path d="M16 16l4 4"/>"#
);
icon!(
    OPEN,
    "o-open",
    r#"<path d="M14 5h5v5M19 5l-8 8M11 6H6a1 1 0 0 0-1 1v11a1 1 0 0 0 1 1h11a1 1 0 0 0 1-1v-5"/>"#
);
#[cfg(not(any(target_os = "android", target_os = "ios")))]
icon!(
    SCREEN,
    "o-screen",
    r#"<rect x="4" y="5" width="16" height="11" rx="2"/><path d="M9 20h6"/>"#
);
#[cfg(not(any(target_os = "android", target_os = "ios")))]
icon!(
    SOUND,
    "o-sound",
    r#"<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z"/><path d="M15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a7.8 7.8 0 0 1 0 11"/>"#
);
#[cfg(not(any(target_os = "android", target_os = "ios")))]
icon!(
    SOUND_OFF,
    "o-sound-off",
    r#"<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z"/><path d="M16 10l4.5 4.5M20.5 10L16 14.5"/>"#
);
icon!(CLOSE, "o-close", r#"<path d="M6 6l12 12M18 6L6 18"/>"#);
icon!(FILE, "o-file", r#"<path d="M7 3h7l5 5v13H7zM14 3v5h5"/>"#);
icon!(
    SHARE,
    "o-share",
    r#"<path d="M12 15V4M8 8l4-4 4 4M5 13v7h14v-7"/>"#
);
icon!(
    STAR,
    "o-star",
    r#"<path fill="currentColor" d="M12 3.500l2.600 5.400 5.900.8-4.300 4.100 1 5.900-5.200-2.800-5.200 2.800 1-5.900-4.300-4.100 5.900-.8z"/>"#
);
icon!(BACK, "o-back", r#"<path d="M15 5l-7 7 7 7"/>"#);
icon!(NEXT, "o-next", r#"<path d="M9 5l7 7-7 7"/>"#);
icon!(
    THINK,
    "o-think",
    r#"<path d="M9 17c0-2-3-3.5-3-7a6 6 0 0 1 12 0c0 3.5-3 5-3 7zM10 20.5h4"/>"#
);
icon!(ALERT, "o-alert", r#"<path d="M12 4l9 15.500H3zM12 10v4.500M12 17.200v.1"/>"#);
icon!(PLAY, "o-play", r#"<path fill="currentColor" d="M8.500 6l9.500 6-9.500 6z"/>"#);
icon!(PAUSE, "o-pause", r#"<path d="M9 6.500v11M15 6.500v11" stroke-width="3"/>"#);
icon!(BELL, "o-bell", r#"<path d="M6 10a6 6 0 0 1 12 0c0 5 2 6.500 2 6.500H4S6 15 6 10zM10 19.500a2.200 2.200 0 0 0 4 0"/>"#);
icon!(SHIELD, "o-shield", r#"<path d="M12 3.500l7 2.500v5.500c0 4.500-3 7.500-7 9-4-1.500-7-4.500-7-9V6z"/>"#);
icon!(DISK, "o-disk", r#"<ellipse cx="12" cy="6.500" rx="7.500" ry="3"/><path d="M4.500 6.500v11c0 1.700 3.400 3 7.500 3s7.500-1.300 7.500-3v-11M4.500 12c0 1.700 3.400 3 7.500 3s7.500-1.300 7.500-3"/>"#);
icon!(HELP, "o-help", r#"<circle cx="12" cy="12" r="8.500"/><path d="M9.500 9.700a2.500 2.500 0 1 1 3.600 2.200c-.8.400-1.100.9-1.100 1.700M12 16.600v.1"/>"#);
icon!(CUP, "o-cup", r#"<path d="M5 9h11.500v5.500a5 5 0 0 1-5 5H10a5 5 0 0 1-5-5zM16.500 10.500H18a2.500 2.500 0 0 1 0 5h-1.600M8.500 3.500v2.500M12.500 3.500v2.500"/>"#);
icon!(TRANSLATE, "o-translate", r#"<path d="M3.500 6.500h9M8 4.500v2M10.700 6.500c-.700 3.700-3 6.300-6.700 8M5.500 9.500c1 2.300 2.700 4 5 5M11.500 20l4.200-10 4.300 10M13 16.700h5.600"/>"#);
icon!(SUN, "o-sun", r#"<circle cx="12" cy="12" r="4"/><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.600 5.600L7 7M17 17l1.400 1.400M5.600 18.400L7 17M17 7l1.400-1.400"/>"#);
icon!(ROUTINE, "o-routine", r#"<circle cx="12" cy="12" r="8.500"/><path d="M12 7.500V12l3 2"/>"#);
icon!(PLUG, "o-plug", r#"<path d="M9 3.500v5M15 3.500v5M6.500 8.500h11v3a5.500 5.500 0 0 1-11 0zM12 17v3.500"/>"#);
icon!(CLOUD, "o-cloud", r#"<path d="M7.500 18.500a4 4 0 0 1-.600-7.950 5.500 5.500 0 0 1 10.650 1A3.500 3.500 0 0 1 17 18.500z"/>"#);
icon!(DEVICES, "o-devices", r#"<path d="M4.500 15V7A1.500 1.500 0 0 1 6 5.500h11A1.500 1.500 0 0 1 18.500 7v1.500M3 18.500h9"/><rect x="15" y="11" width="6" height="9.500" rx="1.500"/>"#);
icon!(BOOK, "o-book", r#"<path d="M5 18.500V6a2.500 2.500 0 0 1 2.500-2.500H19v17H7a2 2 0 0 1 0-4h12M9 8h6"/>"#);
icon!(HELPER, "o-helper", r#"<circle cx="9" cy="8" r="3.500"/><path d="M3 19.500c0-3.300 2.700-5.500 6-5.500s6 2.200 6 5.500M15.500 5a3.500 3.500 0 0 1 0 6.500M17.500 14.500c2.100.700 3.500 2.500 3.500 5"/>"#);
icon!(CODE, "o-code", r#"<path d="M8.500 8l-4 4 4 4M15.500 8l4 4-4 4M13.500 6l-3 12"/>"#);
icon!(ACTIVITY, "o-activity", r#"<path d="M9.500 6.500H20M9.500 12H20M9.500 17.500H20M4 6.500l1 1 1.800-2M4 12l1 1 1.800-2M4 17.500l1 1 1.800-2"/>"#);
icon!(MORE, "o-more", r#"<path d="M6 12h.01M12 12h.01M18 12h.01" stroke-width="2.600"/>"#);
icon!(BRANCH, "o-branch", r#"<path d="M4 12h5M9 12c4 0 3-6 7-6h4M9 12c4 0 3 6 7 6h4M17 3l3 3-3 3M17 15l3 3-3 3"/>"#);
icon!(PIN, "o-pin", r#"<path d="M9 4h6l-.700 6 2.700 3H7l2.700-3zM12 13v7"/>"#);
icon!(
    BENCH,
    "o-bench",
    r#"<path d="M3 10h18M5 10v10M19 10v10M5 15.5h14"/><path d="M8 10V5.5h5V10M16.2 10V7.5"/>"#
);
icon!(FOLDER, "o-folder", r#"<path d="M3.500 18V6.500a1 1 0 0 1 1-1H9l2 2.500h8.500a1 1 0 0 1 1 1V18a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1z"/>"#);
icon!(FOLDER_ADD, "o-folder-add", r#"<path d="M3.500 18V6.500a1 1 0 0 1 1-1H9l2 2.500h8.500a1 1 0 0 1 1 1V18a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1zM12 11v5M9.500 13.500h5"/>"#);
icon!(HEAT, "o-heat", r#"<path d="M10 13.500V6a2 2 0 0 1 4 0v7.500a4 4 0 1 1-4 0zM12 10v6.500"/>"#);
icon!(COMPARE, "o-compare", r#"<rect x="3.500" y="5" width="7" height="14" rx="1.500"/><rect x="13.500" y="5" width="7" height="14" rx="1.500"/>"#);
icon!(LOCK, "o-lock", r#"<rect x="5.500" y="10.500" width="13" height="9.500" rx="2"/><path d="M8.500 10.500V8a3.500 3.500 0 0 1 7 0v2.500M12 14.500v1.500"/>"#);
icon!(SAVE, "o-save", r#"<path d="M12 4v10.500M7.750 10.500L12 14.750l4.250-4.250M5 19.500h14"/>"#);
icon!(PERSON, "o-person", r#"<circle cx="12" cy="8.250" r="3.750"/><path d="M4.500 19.500c.8-3.700 3.700-5.750 7.500-5.750s6.700 2.050 7.500 5.750"/>"#);
icon!(CARD, "o-card", r#"<rect x="3" y="5.500" width="18" height="13" rx="2.500"/><circle cx="8.500" cy="10.750" r="1.750"/><path d="M5.750 15.500c.4-1.300 1.400-2 2.750-2s2.350.7 2.750 2M14.500 10h3.500M14.500 14h3.500"/>"#);
icon!(PHOTO, "o-photo", r#"<rect x="3.500" y="5" width="17" height="14" rx="2"/><circle cx="8.500" cy="10" r="1.500"/><path d="M4 17l5-4.500 3.500 3 3-2.500 5 4"/>"#);

pub static CHATGPT: Icon = Icon {
    name: "o-chatgpt",
    view: 24.0,
    body: r#"<path fill="currentColor" fill-rule="evenodd" d="M9.205 8.658v-2.26c0-.19.072-.333.238-.428l4.543-2.616c.619-.357 1.356-.523 2.117-.523 2.854 0 4.662 2.212 4.662 4.566 0 .167 0 .357-.024.547l-4.71-2.759a.797.797 0 00-.856 0l-5.97 3.473zm10.609 8.8V12.06c0-.333-.143-.57-.429-.737l-5.97-3.473 1.95-1.118a.433.433 0 01.476 0l4.543 2.617c1.309.76 2.189 2.378 2.189 3.948 0 1.808-1.07 3.473-2.76 4.163zM7.802 12.703l-1.95-1.142c-.167-.095-.239-.238-.239-.428V5.899c0-2.545 1.95-4.472 4.591-4.472 1 0 1.927.333 2.712.928L8.23 5.067c-.285.166-.428.404-.428.737v6.898zM12 15.128l-2.795-1.57v-3.33L12 8.658l2.795 1.57v3.33L12 15.128zm1.796 7.23c-1 0-1.927-.332-2.712-.927l4.686-2.712c.285-.166.428-.404.428-.737v-6.898l1.974 1.142c.167.095.238.238.238.428v5.233c0 2.545-1.974 4.472-4.614 4.472zm-5.637-5.303l-4.544-2.617c-1.308-.761-2.188-2.378-2.188-3.948A4.482 4.482 0 014.21 6.327v5.423c0 .333.143.571.428.738l5.947 3.449-1.95 1.118a.432.432 0 01-.476 0zm-.262 3.9c-2.688 0-4.662-2.021-4.662-4.519 0-.19.024-.38.047-.57l4.686 2.71c.286.167.571.167.856 0l5.97-3.448v2.26c0 .19-.07.333-.237.428l-4.543 2.616c-.619.357-1.356.523-2.117.523zm5.899 2.83a5.947 5.947 0 005.827-4.756C22.287 18.339 24 15.84 24 13.296c0-1.665-.713-3.282-1.998-4.448.119-.5.19-.999.19-1.498 0-3.401-2.759-5.947-5.946-5.947-.642 0-1.26.095-1.88.31A5.962 5.962 0 0010.205 0a5.947 5.947 0 00-5.827 4.757C1.713 5.447 0 7.945 0 10.49c0 1.666.713 3.283 1.998 4.448-.119.5-.19 1-.19 1.499 0 3.401 2.759 5.946 5.946 5.946.642 0 1.26-.095 1.88-.309a5.96 5.96 0 004.162 1.713z"/>"#,
};
