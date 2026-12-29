// jsdom doesn't do layout, so it lacks these.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
}
Element.prototype.scrollIntoView ??= () => {}
// It refuses pointers that no real mouse made.
Element.prototype.setPointerCapture = () => {}
