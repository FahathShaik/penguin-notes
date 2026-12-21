"""Shared GTK controls and cached icons."""
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path

from editor import Gtk, Gdk, Gsk, Graphene, Pango, GLib

HERE = Path(__file__).resolve().parent


def text_scale():
    """Return the active GTK text scale relative to 96 DPI (1.0)."""
    settings = Gtk.Settings.get_default()
    dpi = settings.get_property("gtk-xft-dpi") if settings else -1
    if dpi and dpi > 0:
        return max(0.75, min(3.0, dpi / 98304.0))
    return 1.0


class ResponsiveLayout(Gtk.LayoutManager):
    """Allocate the three workspace panes with adaptive width breakpoints."""

    def __init__(self, width_getter):
        super().__init__()
        self._width_getter = width_getter

    def do_measure(self, widget, orientation, for_size):
        if orientation == Gtk.Orientation.HORIZONTAL:
            return (340, 1190, -1, -1)
        min_h, nat_h = 260, 775
        child = widget.get_first_child()
        while child:
            if child.should_layout():
                c_min, c_nat, _, _ = child.measure(Gtk.Orientation.VERTICAL, -1)
                min_h = max(min_h, c_min)
                nat_h = max(nat_h, c_nat)
            child = child.get_next_sibling()
        return (min_h, nat_h, -1, -1)

    def do_allocate(self, widget, width, height, baseline):
        children = []
        child = widget.get_first_child()
        while child:
            if child.should_layout():
                children.append(child)
            child = child.get_next_sibling()
        if not children or width <= 0 or height <= 0:
            return
        if len(children) == 1:
            children[0].allocate(width, height, baseline, None)
            return

        side_w_pref, mid_w_pref = self._width_getter()
        # Identify panes by child order: [side, middle, main] when visible.
        if len(children) == 2:
            first, second = children
            if first.has_css_class("sidebar"):
                first_w = min(side_w_pref, max(160, round(width * 0.42)))
            else:
                first_w = min(mid_w_pref, max(200, round(width * 0.40)))
            first_w = max(1, min(first_w, max(1, width - 220)))
            second_w = max(1, width - first_w)
            widths = [first_w, second_w]
        else:
            side_w = min(side_w_pref, max(160, round(width * 0.28)))
            mid_w = min(mid_w_pref, max(200, round(width * 0.34)))
            min_main = 260 if width < 980 else 320
            if width - side_w - mid_w < min_main:
                avail = max(320, width - min_main)
                total = max(1, side_w + mid_w)
                side_w = max(150, round(side_w * avail / total))
                mid_w = max(170, avail - side_w)
            main_w = max(1, width - side_w - mid_w)
            widths = [side_w, mid_w, main_w]

        x = 0
        for child, w in zip(children, widths):
            transform = Gsk.Transform.new().translate(Graphene.Point().init(x, 0)) if x else None
            child.allocate(w, height, baseline, transform)
            x += w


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
        elif tone == "danger":
            color = b"#f87171" if dark else b"#dc2626"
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


def refresh_icon_scale(scale=None):
    scale = text_scale() if scale is None else scale
    for image in list(_THEMED_ICONS):
        image.set_pixel_size(max(10, round(image._base_size * scale)))


def set_icon_tone(image, tone):
    if getattr(image, "_icon_tone", None) == tone:
        return
    image._icon_tone = tone
    image.set_from_paintable(themed_texture(image._icon_name, _DARK_ICONS, tone))


def icon(name, size=16, tone="auto"):
    if not name:
        return Gtk.Image()
    image = Gtk.Image.new_from_paintable(themed_texture(name, _DARK_ICONS, tone))
    image._icon_name = name
    image._icon_tone = tone
    image._base_size = size
    image.set_pixel_size(max(10, round(size * text_scale())))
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
        pop = action_popover(items(), w.get_root())
        pop.connect("closed", lambda *_: w.set_popover(None))
        w.set_popover(pop)

    w.set_create_popup_func(create)
    return w


DESTRUCTIVE_LABELS = (
    "Move to Recently Deleted",
    "Delete permanently",
    "Delete folder",
    "Empty Recently Deleted",
)


def is_destructive_action(title):
    return any(title.startswith(prefix) for prefix in DESTRUCTIVE_LABELS)


@dataclass
class LibraryEntry:
    path: Path
    activate: Callable
    forget: Callable | None = None


def library_title(path, paths):
    # Keep enough whole folders to tell identically named libraries apart.
    for depth in range(1, len(path.parts) + 1):
        suffix = path.parts[-depth:]
        if all(other == path or other.parts[-depth:] != suffix for other in paths):
            return "  /  ".join(suffix)
    return str(path)


def library_row(entry, paths, run):
    path = entry.path
    current = entry.forget is None
    row = box(css="library-entry")
    tip = f"Open folder in Files — {path}" if current else str(path)
    pick = button(None, tip, lambda: run(entry.activate))
    pick.add_css_class("action")
    pick.set_hexpand(True)
    inner = box(gap=10)
    inner.append(icon("folder", 17, tone="auto" if current else "muted"))
    title = label(library_title(path, paths), "library-title", True)
    title.set_ellipsize(Pango.EllipsizeMode.MIDDLE)
    inner.append(title)
    if current:
        row.add_css_class("current-library")
        inner.append(label("Current", "menu-shortcut"))
        inner.append(label("↗"))
    pick.update_property([Gtk.AccessibleProperty.LABEL], [tip])
    pick.set_child(inner)
    row.append(pick)
    if not current:
        hint = f"Forget {path} without deleting files"
        forget = button(None, hint, lambda: run(entry.forget), "×")
        forget.add_css_class("library-forget")
        forget.update_property([Gtk.AccessibleProperty.LABEL], [hint])
        row.append(forget)
    return row


def library_pages(entries, choose, actions, run, window):
    pages = Gtk.Stack(vhomogeneous=False)
    scale = text_scale()
    width = round(308 * scale)
    if window and window.get_width() > 0:
        # Leave room for the popover padding and shadow on compact windows.
        width = min(width, max(1, window.get_width() - 40))
    pages.set_size_request(width, -1)
    actions.set_propagate_natural_width(False)
    actions.set_min_content_width(-1)
    main = box(True, 2, "library-switcher")
    paths = [entry.path for entry in entries]
    main.append(library_row(entries[0], paths, run))
    if len(entries) > 1:
        main.append(label("Recent libraries", "menu-heading"))
        recent = box(True, 1)
        for entry in entries[1:]:
            recent.append(library_row(entry, paths, run))
        area = scroll(recent)
        area.set_propagate_natural_height(True)
        area.set_max_content_height(round(200 * scale))
        area.set_overlay_scrolling(False)
        main.append(area)

    def navigation(text, symbol, callback):
        item = button(None, text, callback)
        item.add_css_class("action")
        line = box(gap=10)
        if symbol:
            line.append(icon(symbol, 17, tone="muted"))
        line.append(label(text, expand=True))
        item.set_child(line)
        return item

    footer = box(True, 2, "library-footer")
    footer.append(navigation(choose[0], "folder-plus", lambda: run(choose[1])))
    more = navigation("Tools and settings", "commands", lambda: show("tools", back))
    more.get_child().append(label("›", "menu-chevron"))
    footer.append(more)
    main.append(footer)
    tools = box(True, 2)
    back = navigation("‹   Libraries", None, lambda: show("libraries", more))
    tools.append(back)
    tools.append(actions)
    pages.add_named(main, "libraries")
    pages.add_named(tools, "tools")

    def show(name, focus):
        pages.set_visible_child_name(name)
        focus.grab_focus()

    return pages


def action_popover(items, window=None):
    pop = Gtk.Popover(has_arrow=False)
    pop.add_css_class("menu-pop")
    content = box(True, 2)
    libraries = [item for item in items if isinstance(item, LibraryEntry)]
    if libraries:
        choose, *items = [item for item in items if not isinstance(item, LibraryEntry)]

    def run(fn):
        pop.popdown()
        fn()

    for entry in items:
        if isinstance(entry, str):
            content.append(label(entry, "menu-heading"))
            continue
        title, callback, *secondary = entry
        item = button(None, title, lambda f=callback: run(f), title)
        item.add_css_class("action")
        if is_destructive_action(title):
            item.add_css_class("destructive-action")
        item.get_child().set_xalign(0)
        item.get_child().set_ellipsize(Pango.EllipsizeMode.MIDDLE)
        item.get_child().set_max_width_chars(36)
        if secondary and isinstance(secondary[0], str):
            line = box(gap=8)
            line.append(label(title, expand=True))
            line.append(label(secondary[0], "menu-shortcut"))
            item.set_child(line)
            content.append(item)
        elif secondary:
            row = box(gap=2)
            item.set_hexpand(True)
            row.append(item)
            for text, action in secondary:
                extra = button(None, f"{text} {title}", lambda f=action: run(f), text)
                extra.add_css_class("action")
                row.append(extra)
            content.append(row)
        else:
            content.append(item)
    area = scroll(content)
    area.set_propagate_natural_height(True)
    area.set_max_content_height(360 if libraries else 410)
    area.set_min_content_width(192)
    area.set_propagate_natural_width(True)
    area.set_max_content_width(320)
    pop.set_child(library_pages(libraries, choose, area, run, window) if libraries else area)
    return pop
