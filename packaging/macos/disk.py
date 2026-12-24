from pathlib import Path

HERE = Path(defines["here"])
APP = Path(defines["app"])

format = "UDZO"
files = [str(APP)]
symlinks = {"Applications": "/Applications"}
hide_extensions = [APP.name]
icon = str(HERE / "Orryn.icns")

background = str(HERE / "background.png")
window_rect = ((240, 160), (660, 448))
default_view = "icon-view"
show_toolbar = False
show_sidebar = False
show_status_bar = False
show_tab_view = False
show_pathbar = False

icon_size = 128
text_size = 13
icon_locations = {APP.name: (170, 205), "Applications": (490, 205)}
