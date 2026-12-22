import re
from daily import CODE_SPAN, IMAGE, TASK, WIKI, attachment, table_at
from pathlib import Path

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Gsk", "4.0")
gi.require_version("Graphene", "1.0")
from gi.repository import Gdk, GdkPixbuf, Gio, GLib, Graphene, Gsk, Gtk, Pango, PangoCairo

LIST = re.compile(r"^(\s*)([-*] (?:\[[ xX]\] )?|\d+\. )")
QUOTE = re.compile(r"^>\s?")
RULE = re.compile(r"^(?:-{3,}|\*{3,}|_{3,})\s*$")
INLINE = re.compile(r"(\*\*|~~|`|\*)(?=\S)(.+?)(?<!\s)\1")
MD_LINK = re.compile(r"\[([^\]]+)\]\((https?://[^\s)]+)\)")
URL = re.compile(r"(?<![(\w])https?://[^\s<>)\]]+")
HEADING = re.compile(r"^(#{1,6}) ")
EMPTY_HEADING = re.compile(r"(?:#{1,6}|>) ")
TAG = re.compile(r"(?<![\w/])#[\w-]+")
PREFIX = re.compile(r"^(?:#{1,6} |[-*] (?:\[[ xX]\] )?|\d+\. |>\s?)")
CHECKED = re.compile(r"\[[xX]\]")
MARKER_SCALE = 0.42
BOX_SIZE = 18
MIN_MARGIN = 36
COMPACT_MARGIN = 16
MAX_CONTENT_WIDTH = 720
MAX_SCALED_WIDTH = 1040
LIGHT_BG = "#ffffff"
DARK_BG = "#1c1e24"
STYLES = {"**": "bold", "*": "italic", "~~": "strike", "`": "code"}
FONT_PRESETS = ("Default", "Serif", "Monospace")


def installed_font_families():
    font_map = PangoCairo.font_map_get_default()
    if not font_map:
        return []
    seen = set()
    names = []
    for family in font_map.list_families():
        name = family.get_name()
        key = name.casefold()
        if name and key not in seen:
            seen.add(key)
            names.append(name)
    return sorted(names, key=str.casefold)


def font_choices(installed=None):
    families = installed_font_families() if installed is None else installed
    choices = list(FONT_PRESETS)
    seen = {name.casefold() for name in choices}
    for preferred in ("Inter Variable", "Noto Sans", "Adwaita Sans"):
        for family in families:
            if family.casefold() == preferred.casefold() and family.casefold() not in seen:
                choices.append(family)
                seen.add(family.casefold())
    for family in families:
        if family.casefold() not in seen:
            choices.append(family)
            seen.add(family.casefold())
    return choices


def resolve_font_family(name, choices=None):
    if not isinstance(name, str) or not name.strip():
        return "Default"
    options = font_choices() if choices is None else choices
    target = name.strip().casefold()
    for option in options:
        if option.casefold() == target:
            return option
    return "Default"


def css_font_family(name):
    if not name or name == "Default":
        return ""
    if name == "Serif":
        return "font-family: serif;"
    if name == "Monospace":
        return "font-family: monospace;"
    escaped = name.replace("\\", "\\\\").replace('"', '\\"')
    return f'font-family: "{escaped}", sans-serif;'


def adaptive_margins(width, effective_font=16.0, source=False):
    if width <= 0:
        return MIN_MARGIN
    if width >= 540:
        min_margin = MIN_MARGIN
    else:
        min_margin = max(COMPACT_MARGIN, round(COMPACT_MARGIN + max(0, width - 320) * (MIN_MARGIN - COMPACT_MARGIN) / 220))
    if source:
        return min_margin
    max_width = min(MAX_SCALED_WIDTH, round(MAX_CONTENT_WIDTH * max(1.0, effective_font / 16.0)))
    return max(min_margin, (width - max_width) // 2)


class Editor(Gtk.TextView):
    def __init__(self, changed, open_link=None, on_margin=None):
        super().__init__(
            wrap_mode=Gtk.WrapMode.WORD_CHAR,
            left_margin=MIN_MARGIN,
            right_margin=MIN_MARGIN,
            top_margin=8,
            bottom_margin=96,
            pixels_below_lines=8,
            pixels_inside_wrap=4,
        )
        self.add_css_class("editor")
        self.box_size = BOX_SIZE
        self._effective_font = 16.0
        self._last_margin = -1
        self._on_margin = on_margin
        self._dark = False
        self._quote_color = Gdk.RGBA(0.576, 0.773, 0.992, 1.0)
        self._rule_color = Gdk.RGBA(0.898, 0.910, 0.929, 1.0)
        self.words = 0
        self.line_words = []
        self.code_lines = set()
        self.quote_lines = set()
        self.rule_lines = set()
        self.dirty_line = None
        self.task_lines = {}
        self.image_root = None
        self.image_lines = {}
        self.table_rows = {}
        self.edit_table = None
        self.thumbnails = {}
        self.viewport = None
        self.find_query = ""
        self.find_matches = []
        self.find_index = -1
        self.textures = [
            Gdk.Texture.new_from_filename(str(Path(__file__).parent / "icons" / file))
            for file in ("unchecked.svg", "checked.svg")
        ]
        self.b = self.get_buffer()
        self.source = False
        self.loading = False
        self.changed = changed
        self.open_link = open_link
        for name, style in {
            "bold": {"weight": 700},
            "italic": {"style": Pango.Style.ITALIC},
            "strike": {"strikethrough": True},
            "code": {
                "family": "JetBrains Mono, monospace",
                "scale": 0.88,
                "background": "#f1f3f7",
                "foreground": "#1e293b",
            },
            "title": {"weight": 600, "scale": 1.6, "pixels_below_lines": 6},
            "heading": {
                "weight": 600,
                "scale": 1.28,
                "pixels_above_lines": 14,
                "pixels_below_lines": 4,
            },
            "subheading": {
                "weight": 600,
                "scale": 1.08,
                "pixels_above_lines": 10,
                "pixels_below_lines": 2,
            },
            "quote": {
                "foreground": "#596170",
                "style": Pango.Style.ITALIC,
                "left_margin": MIN_MARGIN + 16,
            },
            "rule": {"foreground": LIGHT_BG, "scale": 0.01},
            "link": {"foreground": "#1d4ed8", "underline": Pango.Underline.SINGLE},
            "find": {"background": "#fef08a"},
            "find_current": {"background": "#facc15"},
            # GTK 4.22 + Cairo can abort mapping pointer coordinates with
            # invisible ranges and still draw alpha=0 text. Shrink the markers
            # and paint them in the canvas background color instead.
            "hidden": {"foreground": LIGHT_BG, "scale": 0.01},
            "tag": {"foreground": "#2563eb", "weight": 500},
            "done": {"foreground": "#697386", "strikethrough": True},
            "image": {"pixels_below_lines": 194, "weight": 600},
            "grid-row": {"pixels_below_lines": 38, "editable": False},
            "grid-divider": {"pixels_below_lines": 0, "editable": False},
            "table": {"family": "monospace", "scale": 0.92},
            "task": {
                "pixels_inside_wrap": 4,
            },
            "box": {
                "foreground": LIGHT_BG,
                "family": "monospace",
                "scale": MARKER_SCALE,
            },
        }.items():
            self.b.create_tag(name, **style)
        self.connect("map", self.measure_task_indent)
        self.connect("map", self._update_margins)
        self.connect("notify::width", self._update_margins)
        self.b.connect("insert-text", self.before_edit)
        self.b.connect("delete-range", self.before_edit)
        self.b.connect("changed", self.on_change)
        click = Gtk.GestureClick()
        click.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        click.connect("pressed", self.click)
        self.add_controller(click)
        motion = Gtk.EventControllerMotion()
        motion.connect("motion", self.hover)
        motion.connect("leave", lambda *_: self.set_cursor_from_name("text"))
        self.add_controller(motion)
        keys = Gtk.EventControllerKey()
        keys.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        keys.connect("key-pressed", self.key)
        self.add_controller(keys)

    def _update_margins(self, *_):
        width = self.get_width()
        if width <= 0:
            return
        margin = adaptive_margins(width, self._effective_font, self.source)
        if margin == self._last_margin:
            return
        self._last_margin = margin
        self.set_left_margin(margin)
        self.set_right_margin(margin)
        self.b.get_tag_table().lookup("quote").props.left_margin = margin + 16
        if self._on_margin:
            self._on_margin(margin)

    def do_size_allocate(self, width, height, baseline):
        Gtk.TextView.do_size_allocate(self, width, height, baseline)
        self._update_margins()

    def set_dark(self, dark):
        self._dark = dark
        bg = DARK_BG if dark else LIGHT_BG
        icons_dir = Path(__file__).parent / "icons"
        unchecked_svg = (icons_dir / "unchecked.svg").read_bytes()
        checked_svg = (icons_dir / "checked.svg").read_bytes()
        if dark:
            unchecked_svg = unchecked_svg.replace(
                b'fill="white"', f'fill="{DARK_BG}"'.encode()
            ).replace(b'stroke="#c5ccd7"', b'stroke="#758197"')
            checked_svg = checked_svg.replace(b'fill="#2563eb"', b'fill="#4f8df5"')
            self._quote_color = Gdk.RGBA(0.376, 0.647, 0.980, 0.55)
            self._rule_color = Gdk.RGBA(1.0, 1.0, 1.0, 0.10)
        else:
            self._quote_color = Gdk.RGBA(0.145, 0.388, 0.922, 0.32)
            self._rule_color = Gdk.RGBA(0.059, 0.090, 0.165, 0.09)
        self.textures[0] = Gdk.Texture.new_from_bytes(GLib.Bytes.new(unchecked_svg))
        self.textures[1] = Gdk.Texture.new_from_bytes(GLib.Bytes.new(checked_svg))
        palette = (
            {
                "code": {"background": "#252b37", "foreground": "#d5dceb"},
                "quote": {"foreground": "#9aa3b2"},
                "rule": {"foreground": bg},
                "hidden": {"foreground": bg},
                "box": {"foreground": bg},
                "link": {"foreground": "#6ea8fe"},
                "tag": {"foreground": "#7cb2ff"},
                "done": {"foreground": "#959faf"},
                "find": {"background": "#524419"},
                "find_current": {"background": "#a16207"},
            }
            if dark
            else {
                "code": {"background": "#f1f3f7", "foreground": "#1e293b"},
                "quote": {"foreground": "#596170"},
                "rule": {"foreground": bg},
                "hidden": {"foreground": bg},
                "box": {"foreground": bg},
                "link": {"foreground": "#1d4ed8"},
                "tag": {"foreground": "#2563eb"},
                "done": {"foreground": "#697386"},
                "find": {"background": "#fef08a"},
                "find_current": {"background": "#facc15"},
            }
        )
        table = self.b.get_tag_table()
        for name, props in palette.items():
            tag = table.lookup(name)
            for prop, value in props.items():
                tag.set_property(prop, value)
        self.queue_draw()

    def set_font_size(self, size, scale=1.0):
        effective = max(12.0, size * scale)
        self._effective_font = effective
        self.box_size = max(15, round(effective * 1.08))
        self.b.get_tag_table().lookup("grid-row").props.pixels_below_lines = round(effective) + 22
        self.measure_task_indent()
        self._update_margins()
        self.queue_draw()

    def measure_task_indent(self, *_):
        # Match the rendered prefix including its full-size trailing space.
        layout = self.create_pango_layout("- [ ] ")
        attrs = Pango.AttrList()
        for attr in (
            Pango.attr_scale_new(MARKER_SCALE),
            Pango.attr_family_new("monospace"),
        ):
            attr.end_index = 5
            attrs.insert(attr)
        layout.set_attributes(attrs)
        width = round(layout.get_size().width / Pango.SCALE)
        self.b.get_tag_table().lookup("task").props.indent = -width

    def at(self, i):
        return self.b.get_iter_at_offset(i)

    def cursor(self):
        return self.b.get_iter_at_mark(self.b.get_insert()).get_offset()

    def text(self):
        return self.b.get_text(*self.b.get_bounds(), True)

    def load(self, text):
        self.thumbnails.clear()
        self.loading = True
        self.b.set_enable_undo(False)
        self.b.set_text(text)
        self.b.set_enable_undo(True)
        self.b.place_cursor(self.at(0))
        self.loading = False
        self.render()

    def before_edit(self, buffer, start, *_):
        self.dirty_line = start.get_line()

    def on_change(self, *_):
        if self.loading:
            return
        number = self.dirty_line
        self.dirty_line = None
        # Newlines change the numbering of all following paragraphs. A code
        # fence can change their interpretation even without adding a line.
        if (
            number is None
            or self.b.get_line_count() != len(self.line_words)
            or number in self.code_lines
        ):
            self.render()
        else:
            _, start = self.b.get_iter_at_line(number)
            end = start.copy()
            if not end.ends_line():
                end.forward_to_line_end()
            line = self.b.get_text(start, end, True)
            if line.startswith(("```", "|")) or number in self.table_rows:
                self.render()
            else:
                self.b.remove_all_tags(start, end)
                self.task_lines.pop(number, None)
                self.image_lines.pop(number, None)
                self.quote_lines.discard(number)
                self.rule_lines.discard(number)
                self.words -= self.line_words[number]
                self.line_words[number] = self.word_count(line)
                self.words += self.line_words[number]
                if not self.source:
                    self.style_line(number, start.get_offset(), line)
        if self.find_query:
            self.apply_find(self.find_query, keep_index=True)
        self.changed(self.text())

    @staticmethod
    def word_count(line):
        return sum(
            any(c.isalnum() for c in part) and part.lower() != "[x]"
            for part in line.split()
        )

    def do_snapshot_layer(self, layer, snapshot):
        if self.source:
            return
        if layer == Gtk.TextViewLayer.BELOW_TEXT:
            if not self.quote_lines and not self.rule_lines:
                return
            visible = self.get_visible_rect()
            first = self.get_line_at_y(visible.y)[0].get_line()
            last = self.get_line_at_y(visible.y + visible.height)[0].get_line()
            left = self.get_left_margin()
            width = max(0, self.get_width() - left - self.get_right_margin())
            for number in range(first, last + 1):
                if number in self.quote_lines:
                    _, it = self.b.get_iter_at_line(number)
                    y, h = self.get_line_yrange(it)
                    rect = Graphene.Rect().init(left + 1, y + 2, 3, max(6, h - 10))
                    snapshot.append_color(self._quote_color, rect)
                elif number in self.rule_lines:
                    _, it = self.b.get_iter_at_line(number)
                    y, h = self.get_line_yrange(it)
                    line_y = y + (h - 6) // 2
                    rect = Graphene.Rect().init(left, line_y, width, 1)
                    snapshot.append_color(self._rule_color, rect)
            return
        if layer != Gtk.TextViewLayer.ABOVE_TEXT:
            return
        if not self.task_lines and not self.image_lines and not self.table_rows:
            return
        visible = self.get_visible_rect()
        top, bottom = visible.y, visible.y + visible.height
        # The metadata and editor scroll together in an outer viewport.
        if self.viewport and self.viewport.get_page_size():
            top = max(top, int(self.viewport.get_value()) - self.get_allocation().y - 96)
            bottom = min(bottom, int(self.viewport.get_value() + self.viewport.get_page_size()) + 96)
        first = self.get_line_at_y(top)[0].get_line()
        last = self.get_line_at_y(bottom)[0].get_line()
        for number in range(first, last + 1):
            if number in self.table_rows:
                self.draw_table_row(snapshot, number)
            if name := self.image_lines.get(number):
                texture = self.thumbnails.get(name)
                if texture:
                    it = self.b.get_iter_at_line(number)[1]
                    y, height = self.get_line_yrange(it)
                    width = self.get_width() - self.get_left_margin() - self.get_right_margin()
                    scale = min(1, width / texture.get_width(), 180 / texture.get_height())
                    rect = Graphene.Rect().init(self.get_left_margin(), y + height - 188,
                                                texture.get_width()*scale, texture.get_height()*scale)
                    snapshot.append_texture(texture, rect)
            task = self.task_lines.get(number)
            if task:
                column, checked = task
                _, it = self.b.get_iter_at_line_offset(number, column)
                bounds = self.box_bounds(it)
                snapshot.append_texture(self.textures[checked], bounds)

    def index_table(self, lines, first):
        end = first + 1
        while end < len(lines) and lines[end].startswith("|"):
            end += 1
        parsed = table_at("\n".join(lines[first:end]), 0)
        if parsed:
            rows = parsed[2]
            self.table_rows[first] = (first, 0, rows[0])
            self.table_rows[first + 1] = (first, 0, None)
            for index, cells in enumerate(rows[1:], 1):
                self.table_rows[first + index + 1] = (first, index, cells)

    def draw_table_row(self, snapshot, number):
        first, index, cells = self.table_rows[number]
        if cells is None:
            return
        left = self.get_left_margin()
        width = self.get_width() - left - self.get_right_margin()
        if width <= 0:
            return
        it = self.b.get_iter_at_line(number)[1]
        y, height = self.get_line_yrange(it)
        if index == 0:
            divider = self.b.get_iter_at_line(first + 1)[1]
            height += self.get_line_yrange(divider)[1]
        ink = self.get_style_context().get_color()
        edge = ink.copy()
        edge.alpha = 0.18
        fill = ink.copy()
        fill.alpha = 0.075 if index == 0 else 0.025 if index % 2 == 0 else 0
        snapshot.append_color(fill, Graphene.Rect().init(left, y, width, height))
        if not index:
            snapshot.append_color(edge, Graphene.Rect().init(left, y, width, 1))
        snapshot.append_color(edge, Graphene.Rect().init(left, y + height - 1, width, 1))
        snapshot.append_color(edge, Graphene.Rect().init(left + width - 1, y, 1, height))
        for column, value in enumerate(cells):
            x = left + width * column // len(cells)
            snapshot.append_color(edge, Graphene.Rect().init(x, y, 1, height))
            if not value:
                continue
            layout = self.create_pango_layout(value)
            layout.set_width(max(1, width // len(cells) - 20) * Pango.SCALE)
            layout.set_ellipsize(Pango.EllipsizeMode.END)
            if not index:
                attrs = Pango.AttrList()
                attrs.insert(Pango.attr_weight_new(Pango.Weight.SEMIBOLD))
                layout.set_attributes(attrs)
            top = y + (height - layout.get_pixel_size().height) // 2
            snapshot.save()
            snapshot.translate(Graphene.Point().init(x + 10, top))
            snapshot.append_layout(layout, ink)
            snapshot.restore()

    def cell_at(self, x, y):
        if not self.table_rows or not self.get_editable() or not self.edit_table:
            return None
        bx, by = self.window_to_buffer_coords(Gtk.TextWindowType.WIDGET, int(x), int(y))
        left = self.get_left_margin()
        width = self.get_width() - left - self.get_right_margin()
        if not left <= bx < left + width:
            return None
        it = self.get_line_at_y(by)[0]
        row = self.table_rows.get(it.get_line())
        if row:
            top, height = self.get_line_yrange(it)
            if top <= by < top + height:
                first, index, _ = row
                columns = len(self.table_rows[first][2])
                return first, (bx - left) * columns // width, index
        return None

    def load_thumbnail(self, name):
        if name in self.thumbnails:
            return
        self.thumbnails[name] = None

        def decoded(stream, result):
            try:
                pixbuf = GdkPixbuf.Pixbuf.new_from_stream_finish(result)
                if name in self.image_lines.values():
                    self.thumbnails[name] = Gdk.Texture.new_for_pixbuf(pixbuf)
                    self.queue_draw()
            except GLib.Error:
                pass

        def opened(file, result):
            try:
                stream = file.read_finish(result)
                GdkPixbuf.Pixbuf.new_from_stream_at_scale_async(
                    stream, 960, 360, True, None, decoded)
            except GLib.Error:
                pass

        try:
            path = attachment(self.image_root, name)
            Gio.File.new_for_path(str(path)).read_async(GLib.PRIORITY_LOW, None, opened)
        except (OSError, ValueError):
            pass

    def render(self):
        self.table_rows.clear()
        self.image_lines.clear()
        self.task_lines.clear()
        self.code_lines.clear()
        self.quote_lines.clear()
        self.rule_lines.clear()
        self.b.remove_all_tags(*self.b.get_bounds())
        lines = self.text().split("\n")
        self.line_words = [self.word_count(line) for line in lines]
        self.words = sum(self.line_words)
        self._update_margins()
        if self.source:
            if self.find_query:
                self.apply_find(self.find_query, keep_index=True)
            return
        offset = 0
        fenced = False
        for number, line in enumerate(lines):
            fence = line.startswith("```")
            if fenced or fence:
                self.code_lines.add(number)
                self.b.apply_tag_by_name(
                    "code", self.at(offset), self.at(offset + len(line))
                )
                if fence:
                    fenced = not fenced
            else:
                if line.startswith("|") and (not number or not lines[number - 1].startswith("|")):
                    self.index_table(lines, number)
                self.style_line(number, offset, line)
            offset += len(line) + 1
        if self.find_query:
            self.apply_find(self.find_query, keep_index=True)

    def style_line(self, number, offset, line):
        def tag(name, a, b):
            if b > a:
                self.b.apply_tag_by_name(name, self.at(offset + a), self.at(offset + b))

        if self.image_root and line.startswith("![") and (image := IMAGE.fullmatch(line)):
            self.image_lines[number] = image[2]
            tag("image", 0, len(line))
            tag("hidden", image.end(1) + 1, len(line))
            self.load_thumbnail(image[2])
            return
        if number in self.table_rows:
            tag("hidden", 0, len(line))
            tag("grid-divider" if self.table_rows[number][2] is None else "grid-row", 0, len(line))
            return
        if line.startswith("|") and line.endswith("|"):
            tag("table", 0, len(line))
            return
        heading = HEADING.match(line)
        task = TASK.match(line)
        quote = QUOTE.match(line)
        rule = RULE.match(line)
        if heading:
            tag("hidden", 0, heading.end())
            tag(
                "title"
                if len(heading[1]) == 1
                else "heading"
                if len(heading[1]) == 2
                else "subheading",
                heading.end(),
                len(line),
            )
        elif task:
            # Store columns relative to the line so earlier edits do not
            # invalidate positions of subsequent checkboxes.
            self.task_lines[number] = (len(task[1]), task[2] != " ")
            tag("task", 0, len(line))
            tag("box", len(task[1]), task.end() - 1)
            if task[2] != " ":
                tag("done", task.end(), len(line))
        elif quote:
            self.quote_lines.add(number)
            tag("quote", 0, len(line))
            tag("hidden", 0, quote.end())
        elif rule:
            self.rule_lines.add(number)
            tag("rule", 0, len(line))
        elif not offset and not LIST.match(line):
            tag("title", 0, len(line))
        for m in INLINE.finditer(line):
            tag("hidden", m.start(), m.start(2))
            tag(STYLES[m[1]], m.start(2), m.end(2))
            tag("hidden", m.end(2), m.end())
        link_spans = []
        if "[[" in line:
            for m in WIKI.finditer(line):
                tag("link", m.start(), m.end())
                link_spans.append(m.span())
        for m in MD_LINK.finditer(line):
            tag("hidden", m.start(), m.start(1))
            tag("link", m.start(1), m.end(1))
            tag("hidden", m.end(1), m.end())
            link_spans.append(m.span())
        for m in URL.finditer(line):
            a, b = m.span()
            if not any(la <= a and b <= lb for la, lb in link_spans):
                tag("link", a, b)
                link_spans.append((a, b))
        skip_spans = link_spans + [m.span() for m in CODE_SPAN.finditer(line)]
        for m in TAG.finditer(line):
            a, b = m.span()
            if not any(la <= a and b <= lb for la, lb in skip_spans):
                tag("tag", a, b)

    def replace(self, a, b, value, select=None):
        self.b.begin_user_action()
        self.b.delete(self.at(a), self.at(b))
        self.b.insert(self.at(a), value)
        if select:
            self.b.select_range(self.at(select[1]), self.at(select[0]))
        else:
            self.b.place_cursor(self.at(a + len(value)))
        self.b.end_user_action()
        self.grab_focus()

    def format(self, marker):
        if not self.get_editable():
            return
        bounds = self.b.get_selection_bounds()
        a, b = [i.get_offset() for i in bounds] if bounds else [self.cursor()] * 2
        text = self.text()
        if marker in STYLES:
            n = len(marker)
            if a >= n and text[a - n : a] == marker and text[b : b + n] == marker:
                self.replace(a - n, b + n, text[a:b], (a - n, b - n))
            else:
                value = text[a:b] or "text"
                self.replace(a, b, marker + value + marker, (a + n, a + n + len(value)))
        else:
            start = text.rfind("\n", 0, a) + 1
            end = text.find("\n", max(a, b - 1))
            end = len(text) if end < 0 else end
            lines = text[start:end].split("\n")
            clear = all(line.startswith(marker) for line in lines)
            result = []
            for i, line in enumerate(lines):
                body = PREFIX.sub("", line)
                prefix = f"{i + 1}. " if marker == "1. " else marker
                result.append(("" if clear else prefix) + body)
            self.replace(start, end, "\n".join(result))

    def box_bounds(self, marker):
        # The transparent Markdown marker is smaller than the body font.
        # Its trailing space is full-size even for an empty checklist item.
        x = self.get_iter_location(marker).x
        space = self.get_iter_location(self.at(marker.get_offset() + 5))
        size = self.box_size
        y = space.y + (space.height - size) // 2
        return Graphene.Rect().init(x, y, size, size)

    def task_at(self, x, y):
        if not self.get_editable() or not self.task_lines:
            return None
        bx, by = self.window_to_buffer_coords(Gtk.TextWindowType.WIDGET, int(x), int(y))
        # GTK can abort when converting x to a byte index near invisible
        # Markdown. Only the paragraph and its painted checkbox matter here.
        it, _ = self.get_line_at_y(by)
        task = self.task_lines.get(it.get_line())
        if task:
            column, _ = task
            index = it.get_offset() + column
            bounds = self.box_bounds(self.at(index))
            if bounds.contains_point(Graphene.Point().init(bx, by)):
                return index + 3  # character inside the Markdown brackets
        return None

    def link_at(self, x, y):
        if self.source:
            return None
        bx, by = self.window_to_buffer_coords(Gtk.TextWindowType.WIDGET, int(x), int(y))
        line_it, _ = self.get_line_at_y(by)
        end_it = line_it.copy()
        if not end_it.ends_line():
            end_it.forward_to_line_end()
        line = self.b.get_text(line_it, end_it, True)
        if "http" not in line and "[[" not in line:
            return None
        ok, it = self.get_iter_at_location(bx, by)
        if not ok or it.get_line() != line_it.get_line():
            return None
        col = it.get_line_offset()
        for m in WIKI.finditer(line):
            if m.start() <= col < m.end():
                return m[0]
        for m in MD_LINK.finditer(line):
            if m.start() <= col <= m.end():
                return m[2]
        for m in URL.finditer(line):
            if m.start() <= col <= m.end():
                return m[0]
        return None

    def hover(self, controller, x, y):
        pointer = self.cell_at(x, y) is not None or self.task_at(x, y) is not None
        if not pointer and controller is not None:
            state = controller.get_current_event_state()
            if state & Gdk.ModifierType.CONTROL_MASK:
                pointer = self.link_at(x, y) is not None
        self.set_cursor_from_name("pointer" if pointer else "text")

    def click(self, gesture, count, x, y):
        if cell := self.cell_at(x, y):
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)
            first, column, row = cell
            if count == 1:
                self.b.place_cursor(self.b.get_iter_at_line(first)[1])
                self.edit_table(column, row)
            return
        pos = self.task_at(x, y)
        if pos is not None:
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)
            if count != 1:
                return
            # A one-character toggle leaves all existing text offsets unchanged.
            caret = self.cursor()
            anchor = self.b.get_iter_at_mark(self.b.get_selection_bound()).get_offset()
            value = "x" if self.at(pos).get_char() == " " else " "
            self.replace(pos, pos + 1, value, (anchor, caret))
            return
        state = (
            gesture.get_current_event_state()
            if hasattr(gesture, "get_current_event_state")
            else 0
        )
        if count == 1 and (state & Gdk.ModifierType.CONTROL_MASK) and self.open_link:
            url = self.link_at(x, y)
            if url:
                gesture.set_state(Gtk.EventSequenceState.CLAIMED)
                self.open_link(url)

    def toggle_task_line(self):
        if not self.get_editable():
            return
        it = self.b.get_iter_at_mark(self.b.get_insert())
        caret = it.get_offset()
        start = it.copy()
        start.set_line_offset(0)
        end = it.copy()
        if not end.ends_line():
            end.forward_to_line_end()
        line = self.b.get_text(start, end, True)
        base = start.get_offset()
        if m := TASK.match(line):
            pos = base + len(m[1]) + 3
            value = "x" if m[2] == " " else " "
            self.replace(pos, pos + 1, value, (caret, caret))
        elif m := LIST.match(line):
            prefix = m[1] + "- [ ] "
            self.replace(
                base,
                base + m.end(),
                prefix,
                (max(base + len(prefix), caret + len(prefix) - m.end()),) * 2,
            )
        else:
            self.replace(base, base, "- [ ] ", (caret + 6, caret + 6))

    def indent_lines(self, outdent=False):
        bounds = self.b.get_selection_bounds()
        a_it, b_it = bounds if bounds else (self.b.get_iter_at_mark(self.b.get_insert()),) * 2
        start = a_it.copy()
        start.set_line_offset(0)
        end = b_it.copy()
        if bounds and end.get_line() > start.get_line() and end.get_line_offset() == 0:
            end.backward_char()
        if not end.ends_line():
            end.forward_to_line_end()
        block = self.b.get_text(start, end, True)
        lines = block.split("\n")
        if not any(LIST.match(line) or QUOTE.match(line) for line in lines):
            return False
        if outdent:
            updated = [
                line[2:] if line.startswith("  ") else line[1:] if line.startswith(" ") else line
                for line in lines
            ]
        else:
            updated = ["  " + line if line else line for line in lines]
        s_off = start.get_offset()
        e_off = end.get_offset()
        new_text = "\n".join(updated)
        if bounds:
            self.replace(s_off, e_off, new_text, (s_off, s_off + len(new_text)))
        else:
            delta = len(new_text) - len(block)
            pos = max(s_off, a_it.get_offset() + delta)
            self.replace(s_off, e_off, new_text, (pos, pos))
        return True

    def apply_find(self, query, *, keep_index=False):
        start, end = self.b.get_bounds()
        self.b.remove_tag_by_name("find", start, end)
        self.b.remove_tag_by_name("find_current", start, end)
        self.find_query = query
        self.find_matches = []
        if not query:
            self.find_index = -1
            return 0
        hay = self.text().casefold()
        needle = query.casefold()
        pos = 0
        step = len(needle)
        while (idx := hay.find(needle, pos)) >= 0:
            match_end = idx + len(query)
            self.find_matches.append((idx, match_end))
            self.b.apply_tag_by_name("find", self.at(idx), self.at(match_end))
            pos = idx + step
        if not self.find_matches:
            self.find_index = -1
            return 0
        if not keep_index or self.find_index < 0 or self.find_index >= len(self.find_matches):
            self.find_index = 0
        self.select_find_match(self.find_index, scroll=not keep_index)
        return len(self.find_matches)

    def select_find_match(self, index, *, scroll=True):
        start, end = self.b.get_bounds()
        self.b.remove_tag_by_name("find_current", start, end)
        if not self.find_matches:
            self.find_index = -1
            return -1
        self.find_index = index % len(self.find_matches)
        a, b = self.find_matches[self.find_index]
        it_a, it_b = self.at(a), self.at(b)
        self.b.apply_tag_by_name("find_current", it_a, it_b)
        if scroll:
            self.scroll_to_iter(it_a, 0.2, False, 0.0, 0.5)
        return self.find_index

    def replace_current(self, replacement):
        if not self.get_editable() or not self.find_matches or self.find_index < 0:
            return 0
        a, b = self.find_matches[self.find_index]
        self.b.begin_user_action()
        self.b.delete(self.at(a), self.at(b))
        self.b.insert(self.at(a), replacement)
        self.b.end_user_action()
        return len(self.find_matches)

    def replace_all(self, query, replacement):
        if not self.get_editable() or not query:
            return 0
        hay = self.text().casefold()
        needle = query.casefold()
        spans = []
        pos = 0
        step = len(needle)
        while (idx := hay.find(needle, pos)) >= 0:
            spans.append((idx, idx + len(query)))
            pos = idx + step
        if not spans:
            return 0
        self.b.begin_user_action()
        for a, b in reversed(spans):
            self.b.delete(self.at(a), self.at(b))
            self.b.insert(self.at(a), replacement)
        self.b.end_user_action()
        self.apply_find(query)
        return len(spans)

    def clear_find(self):
        self.find_query = ""
        self.find_matches = []
        self.find_index = -1
        start, end = self.b.get_bounds()
        self.b.remove_tag_by_name("find", start, end)
        self.b.remove_tag_by_name("find_current", start, end)

    def key(self, controller, key, code, state):
        if not self.get_editable():
            return False
        if (
            key in (Gdk.KEY_Return, Gdk.KEY_KP_Enter)
            and (state & Gdk.ModifierType.CONTROL_MASK)
        ):
            self.toggle_task_line()
            return True
        if self.source:
            return False
        if key in (Gdk.KEY_Tab, Gdk.KEY_ISO_Left_Tab):
            outdent = key == Gdk.KEY_ISO_Left_Tab or bool(
                state & Gdk.ModifierType.SHIFT_MASK
            )
            return self.indent_lines(outdent=outdent)
        if (
            key not in (Gdk.KEY_BackSpace, Gdk.KEY_Return, Gdk.KEY_KP_Enter)
            or self.b.get_selection_bounds()
        ):
            return False
        it = self.b.get_iter_at_mark(self.b.get_insert())
        pos = it.get_offset()
        line_start = it.copy()
        line_start.set_line_offset(0)
        start = line_start.get_offset()
        line = self.b.get_text(line_start, it, True)
        m = LIST.match(line) or QUOTE.match(line)
        if key == Gdk.KEY_BackSpace and EMPTY_HEADING.fullmatch(line):
            self.replace(start, pos, "")
            return True
        if (
            key not in (Gdk.KEY_Return, Gdk.KEY_KP_Enter)
            or not m
            or state & Gdk.ModifierType.SHIFT_MASK
        ):
            return False
        if m.end() == len(line):
            self.replace(start, pos, "")
        elif m.re is QUOTE:
            self.replace(pos, pos, "\n> ")
        else:
            prefix = m[2]
            if prefix[0].isdigit():
                prefix = f"{int(prefix[:-2]) + 1}. "
            self.replace(pos, pos, "\n" + m[1] + CHECKED.sub("[ ]", prefix))
        return True
