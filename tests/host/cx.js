// What a mod is given to ask for time, a redraw or its own work with.
import { focus, handle } from "./gpui.js";

// Like Herdr's, a cx is good for the call it was made for, and a spawned one
// until its function is through. Kept and used later, it throws.
export const drawing = { notify() {} };
export function context() {
  let live = true;
  const use = (f) => (...args) => {
    if (!live) throw new TypeError("cx is no longer valid: it was captured during an earlier call and used later");
    return f(...args);
  };
  const own = {
    notify: use(() => drawing.notify()), stop_propagation: use(() => {}), focus_handle: use(handle),
    spawn: use((f) => {
      const inner = context();
      const p = Promise.resolve(f(inner.cx));
      p.catch((e) => { failed ??= e; }).finally(inner.end);
      return p;
    }),
    timer: {
      after: use((ms, f) => { const t = setTimeout(() => f(now()), ms); t.unref(); return { cancel: () => clearTimeout(t) }; }),
      every: use((ms, f) => { const t = setInterval(() => f(now()), ms); t.unref(); return { cancel: () => clearInterval(t) }; }),
    },
  };
  return { cx: own, end: () => { live = false; } };
}
// For one call: it ends before anything that call awaits goes on.
export function now() {
  const { cx, end } = context();
  queueMicrotask(end);
  return cx;
}
Object.defineProperty(focus, "cx", { get: now });
// What a spawned function failed with, since the last time this was asked.
let failed;
export function trouble() {
  const e = failed;
  failed = null;
  return e;
}
