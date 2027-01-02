// A task's pictures, large: what its options look like side by side, or one
// picture by itself. The list and the pane open it, and hand it what to show. Of
// a movie or a page it has the still, and the browser shows the rest.
import { View, div, image, svg } from "gpui-kit";
import { v_flex, h_flex, Button } from "gpui-base";
import { closeOverlay, props, run, settings, shared, theme } from "herdr";
import { bring, isHere, play } from "./host.js";
import { fade, fitted, kindOf, opening, readable } from "./lib.js";

export default class Look extends View {
  init(_props, cx) {
    const { all = [], at = null, folder, id, list, many, open, overlay, title } = props() ?? {};
    this.all = all; // every picture: { file, width, height, label, option, movie }
    this.at = at; // which of them shows. null: the options, side by side
    this.playing = null; // the movie that is on its way to the browser
    this.trouble = null; // why it didn't get there
    this.folder = folder;
    this.id = id;
    this.list = list; // the name of the mod that has the list
    this.many = many; // whether you can tick several options
    this.open = open; // whether the question still waits for an answer
    this.overlay = overlay;
    this.title = title;
    this.size = null;
    this.options = this.all.filter((p) => p.option !== undefined);
    if (!this.options.length) this.at ??= 0;
    this.focus = cx.focus_handle();
    if (this.overlay) this.focus.focus();
    for (const { file } of this.all.filter((p) => !isHere(p.file))) this.fetch(cx, file);
  }

  // A picture of a list on another computer. Its place is there already.
  fetch(cx, file) {
    cx.spawn(async (cx) => {
      try { await bring(file); } catch (e) { this.trouble = String(e?.message ?? e); }
      cx.notify();
    });
  }

  close() { if (this.overlay) closeOverlay(this.overlay); }

  // Side by side there are only the options, so from there it starts anew.
  step(by) { this.at = this.at === null ? (by > 0 ? 0 : this.all.length - 1) : (this.at + by + this.all.length) % this.all.length; }

  // The list knows what may be chosen, and keeps it until it is sent.
  choose(option) { if (this.open && option !== undefined) run(`${this.list}.key ${option + 1}`); }

  chosen({ label, option }) {
    const mine = shared(`${this.list}.unsent`)?.[this.id];
    return option !== undefined && Boolean(this.many ? mine?.ticked?.includes(label) : label && mine?.choice === label);
  }

  // What a click on "Play" is about: this one, or the first of those side by side.
  movie() { return this.at === null ? this.options.find((p) => p.movie)?.movie : this.all[this.at]?.movie; }

  play(cx, movie = this.movie()) {
    if (!movie || this.playing) return;
    this.playing = movie;
    this.trouble = null;
    cx.spawn(async (cx) => {
      try { await play(this.id, movie); } catch (e) { this.trouble = String(e?.message ?? e); }
      this.playing = null;
      cx.notify();
    });
  }

  key(e, cx) {
    const k = e.keystroke;
    if (k === "left" || k === "h") this.step(-1);
    else if (k === "right" || k === "l") this.step(1);
    else if (k === "c" && this.options.length > 1) this.at = this.at === null ? 0 : null;
    else if (k === "c" || k === "escape") this.close();
    else if (k === "p" && this.movie()) this.play(cx);
    else if (k === "0" && this.many && this.open) run(`${this.list}.key 0`);
    else if (this.options.some((p) => String(p.option + 1) === k)) this.choose(Number(k) - 1);
    else return;
    cx.stop_propagation();
    cx.notify();
  }

  button(id, label, key, t, onClick) {
    return Button.new(id).h(28).px(10).gap(8).flex().flex_none().items_center().rounded(7).border_1().border_color(t.border).text_size(12).font_medium().cursor_pointer().hover((s) => s.bg(t.hover))
      .on_click((_e, cx) => { onClick(cx); cx.notify(); }).child(label).child(div().text_size(11).text_color(t.muted).child(key));
  }

  badge({ movie }, w, h) {
    const size = Math.min(64, w - 8, h - 8);
    const busy = this.playing === movie;
    const { does, sign } = opening(movie);
    const icon = svg(`mods/${this.list}/${busy ? "spinner" : sign}.svg`).size(size * 0.45).flex_none().text_color("#ffffff");
    return h_flex().absolute().left(0).top(0).w(w).h(h).items_center().justify_center()
      .child(div().id(`play-${movie}`).size(size).rounded_full().flex().items_center().justify_center().bg("#000000b0").cursor_pointer().hover((s) => s.bg("#000000d8")).accessibility_label(does).tooltip(does)
        .on_click((_e, cx) => { cx.stop_propagation(); this.play(cx, movie); cx.notify(); }).child(busy ? icon.spin(900) : icon));
  }

  one(p, t, room, height, onClick) {
    const { w, h } = fitted(p, room - 26, height); // 12 px on each side, and its border
    const chosen = this.chosen(p);
    const i = this.all.indexOf(p);
    const box = () => div().size(18).flex_none().flex().items_center().justify_center().rounded(5).border_1().border_color(chosen ? t.accent : t.border).text_size(11).text_color(t.muted);
    const tick = () => box().when(!chosen, (el) => el.border_color(t.muted)).when(chosen, (el) => el.bg(t.accent).child(svg(`mods/${this.list}/check.svg`).size(12).text_color(readable(t.accent, t.accent_foreground, t.foreground, t.background))));
    return v_flex().id(`look-${i}`).w(room).flex_none().gap(10).items_center().rounded(9).py(12).border_1().border_color(chosen ? t.accent : fade(t.border, "00")).bg(chosen ? fade(t.accent, "1c") : fade(t.hover, "00"))
      .when(Boolean(onClick), (el) => el.cursor_pointer().when(!chosen, (el) => el.hover((s) => s.bg(t.hover))).on_click((_e, cx) => { onClick(); cx.notify(); }))
      .child(h_flex().max_w(room - 24).gap(8).items_center()
        .when(p.option !== undefined, (el) => el.child(this.many ? tick() : box().child(String(p.option + 1))))
        .child(div().min_w(0).line_height("19px").font_semibold().child(p.label || kindOf(p)))
        .when(Boolean(p.note), (el) => el.child(div().flex_none().text_size(11.5).text_color(t.muted).child(p.note)))
        .when(this.many && p.option !== undefined, (el) => el.child(div().flex_none().text_size(11).text_color(t.muted).child(String(p.option + 1)))))
      .child(div().relative().w(w + 2).h(h + 2).flex_none().rounded(8).overflow_hidden().border_1().border_color(t.border).bg(t.hover).when(isHere(p.file), (el) => el.child(image(`${this.folder}/${p.file}`).w(w).h(h))).when(Boolean(p.movie), (el) => el.child(this.badge(p, w, h))));
  }

  body(t) {
    if (!this.size || !this.all.length) return div().flex_1();
    const zoom = settings().zoom;
    const width = this.size.width / zoom - 32;
    const height = this.size.height / zoom - 46 - 100;
    if (this.at !== null) return h_flex().flex_1().min_h(0).items_center().justify_center().child(this.one(this.all[this.at], t, width, height));
    const gap = 12;
    const room = Math.max(220, (width - gap * (this.options.length - 1)) / this.options.length);
    return div().id("options").flex().flex_1().min_h(0).overflow_x_scrollbar().items_center().px(16)
      .child(h_flex().flex_none().items_start().gap(gap).children(this.options.map((p) => this.one(p, t, room, height, this.open ? () => this.choose(p.option) : null))));
  }

  render() {
    const t = theme();
    const side = this.at === null;
    return v_flex().id("herdbook-look").on_size_change((size, cx) => { this.size = size; cx.notify(); }).size_full().min_h(0).overflow_hidden().bg(t.background).text_color(t.foreground).text_size(13).track_focus(this.focus).on_key_down((e, cx) => this.key(e, cx))
      .child(h_flex().h(46).flex_none().pl(18).pr(10).gap(8).items_center().border_b(1).border_color(t.border)
        .child(div().flex_1().min_w(0).truncate().text_size(14).font_semibold().child(this.title ?? "Pictures"))
        .when(Boolean(this.movie()), (el) => el.child(this.button("play", opening(this.movie()).does, "p", t, (cx) => this.play(cx))))
        .when(!side && this.all.length > 1, (el) => el.child(div().flex_none().text_size(12).text_color(t.muted).child(`${this.at + 1} of ${this.all.length}`)).child(this.button("before", "Previous", "←", t, () => this.step(-1))).child(this.button("next", "Next", "→", t, () => this.step(1))))
        .when(this.options.length > 1, (el) => el.child(this.button("side", side ? "One at a time" : "Side by side", "c", t, () => { this.at = side ? 0 : null; })))
        .child(this.button("close", "Close", "esc", t, () => this.close())))
      .when(Boolean(this.trouble), (el) => el.child(div().w_full().flex_none().px(18).py(8).border_b(1).border_color(t.border).text_size(12).line_height("17px").text_color(t.blocked).child(this.trouble)))
      .child(this.body(t));
  }
}
