"""Shared GTK controls and cached icons."""
from pathlib import Path

from editor import Gtk, Gdk, Pango, GLib

HERE = Path(__file__).resolve().parent


def box(vertical=False, gap=0, css=None):
    widget = Gtk.Box(
        orientation=Gtk.Orientation.VERTICAL
        if vertical
        else Gtk.Orientation.HORIZONTAL,
        spacing=gap,
    )
    if css:
        widget.add_css_class(css)
    return widget


def pad(widget, n):
    widget.set_margin_start(n)
    widget.set_margin_end(n)
    return widget


def label(text, css="", expand=False):
    widget = Gtk.Label(label=text, xalign=0, hexpand=expand)
    if css:
        widget.add_css_class(css)
    if expand:
        widget.set_ellipsize(Pango.EllipsizeMode.END)
        widget.set_width_chars(1)
        widget.set_max_width_chars(1)
    return widget


_ICON_CACHE = {}
_THEMED_ICONS = set()
_DARK_ICONS = False


def themed_texture(name, dark, tone="auto"):
    key = (name, dark, tone)
    tex = _ICON_CACHE.get(key)
    if tex is None:
        svg = (HERE / "icons" / f"{name}.svg").read_bytes()
        if tone == "muted":
            color = b"#98a5bb" if dark else b"#687284"
            svg = svg.replace(b'stroke="#363638"', b'stroke="' + color + b'"').replace(
                b'stroke="#d79605"', b'stroke="' + color + b'"'
            )
        elif dark:
            svg = svg.replace(b'stroke="#363638"', b'stroke="#cbd5e1"').replace(
                b'stroke="#d79605"', b'stroke="#60a5fa"'
            )
        else:
            svg = svg.replace(b'stroke="#363638"', b'stroke="#3f4654"').replace(
                b'stroke="#d79605"', b'stroke="#2563eb"'
            )
        tex = Gdk.Texture.new_from_bytes(GLib.Bytes.new(svg))
        _ICON_CACHE[key] = tex
    return tex


def refresh_themed_icons(dark):
    global _DARK_ICONS
    _DARK_ICONS = dark
    for image in list(_THEMED_ICONS):
        image.set_from_paintable(
            themed_texture(image._icon_name, dark, image._icon_tone)
        )


def icon(name, size=16, tone="auto"):
    if not name:
        return Gtk.Image()
    image = Gtk.Image.new_from_paintable(themed_texture(name, _DARK_ICONS, tone))
    image._icon_name = name
    image._icon_tone = tone
    image.set_pixel_size(size)
    _THEMED_ICONS.add(image)
    image.connect("destroy", lambda w, s=_THEMED_ICONS: s.discard(w))
    return image


def button(name, tip, callback, text=None, size=16, tone="auto"):
    w = Gtk.Button(tooltip_text=tip, valign=Gtk.Align.CENTER, focus_on_click=False)
    if text:
        w.set_label(text)
    elif name:
        w.set_child(icon(name, size=size, tone=tone))
    w.connect("clicked", lambda *_: callback())
    return w


def separator():
    sep = Gtk.Box()
    sep.add_css_class("toolbar-sep")
    sep.set_valign(Gtk.Align.CENTER)
    return sep


def scroll(widget):
    w = Gtk.ScrolledWindow(vexpand=True)
    w.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
    w.set_child(widget)
    return w


def clear(widget):
    while child := widget.get_first_child():
        widget.remove(child)


def menu(name, tip, items, text=None, size=16):
    w = Gtk.MenuButton(tooltip_text=tip, valign=Gtk.Align.CENTER)
    w.set_child(label(text) if text else icon(name, size=size))
    w.set_has_frame(False)

    def create(*_):
        pop = action_popover(items())
        pop.connect("closed", lambda *_: w.set_popover(None))
        w.set_popover(pop)

    w.set_create_popup_func(create)
    return w


def action_popover(items):
    pop = Gtk.Popover(has_arrow=False)
    pop.add_css_class("menu-pop")
    content = box(True, 2)

    def run(fn):
        pop.popdown()
        fn()

    for title, callback in items:
        item = button(None, title, lambda f=callback: run(f), title)
        item.add_css_class("action")
        item.get_child().set_xalign(0)
        item.get_child().set_ellipsize(Pango.EllipsizeMode.MIDDLE)
        item.get_child().set_max_width_chars(36)
        content.append(item)
    area = scroll(content)
    area.set_propagate_natural_height(True)
    area.set_max_content_height(410)
    area.set_min_content_width(192)
    area.set_propagate_natural_width(True)
    area.set_max_content_width(320)
    pop.set_child(area)
    return pop
