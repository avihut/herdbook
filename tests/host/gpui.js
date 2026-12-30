// Stands in for gpui-kit and gpui-base: elements remember what they were given.
class Element {
  constructor(id) { this.id_ = id; this.kids = []; this.on = {}; this.text = ""; this.card = null; }
  id(id) { this.id_ = id; return this; }
  when(yes, f) { return yes ? f(this) : this; }
  child(c) { return this.children([c]); }
  children(list) {
    for (const c of list) {
      if (c === null || c === undefined) throw new Error("not a child");
      this.kids.push(c);
    }
    return this;
  }
  hover(f) { f(element()); return this; }
  trigger(el) { return this.child(el); }
  content(el) { this.card = el; return this; }
}
const proxy = { get(target, name, self) {
  if (name in target || typeof name === "symbol") return target[name];
  if (/^on_/.test(name)) return (...args) => { target.on[args.length > 1 ? `${name}:${args[0]}` : name] = args.at(-1); return self; };
  return (value) => { target[`$${name}`] = value ?? true; return self; };
} };
export const element = (id) => new Proxy(new Element(id), proxy);
export class View {}
export const div = () => element();
export const svg = () => element();
export const image = (path) => { const el = element(); el.path = path; return el; };
export const v_flex = () => element();
export const h_flex = () => element();
export const Button = { new: (id) => element(id) };
export const HoverCard = { new: (id) => element(id) };
// Its content is drawn above everything else, and only while there is any.
export const Popup = { new(id, trigger) { const el = element(id).child(trigger); el.content = (menu) => el.child(menu); return el; } };
export const TextView = { markdown: (id, text) => element(id).child(text) };
export const ScrollHandle = { new: () => ({ asked: [], scroll_to_item(i) { this.asked.push(i); }, offset: () => ({ x: 0, y: 0 }), viewport_size: () => ({ width: 368, height: 600 }) }) };

export const focus = { now: null };
const focusable = (more) => {
  const self = { ...more, handlers: {},
    focus() {
      const was = focus.now;
      focus.now = self;
      if (was === self) return;
      was?.handlers.blur?.({}, focus.cx);
      self.handlers.focus?.({}, focus.cx);
    } };
  return self;
};
// Only a handle can be asked whether it has the keyboard. A text field can't.
export const handle = () => { const self = focusable({}); self.is_focused = () => focus.now === self; return self; };
const state = { new: () => {
  let value = "";
  const self = focusable({
    value: () => value, set_value(v) { value = v; }, set_auto_grow(...rows) { self.rows = rows; }, selected_range: () => ({ start: value.length, end: value.length }), set_selected_range() {},
    on(event, f) { self.handlers[event] = f; return true; },
    // Typing, a character at a time, as the app does it. Enter is also told by
    // itself, with the keys that were held.
    type(text, held = {}) {
      for (const c of text) {
        value += c;
        self.handlers.change?.({}, focus.cx);
        if (c === "\n") self.handlers.submit?.({ secondary: false, shift: false, ...held }, focus.cx);
      }
    },
    paste(text) { value += text; self.handlers.change?.({}, focus.cx); },
  });
  return self;
} };
export const InputState = state;
export const TextareaState = state;
export const Input = { new: () => element() };
export const Textarea = { new: () => element("field") };
