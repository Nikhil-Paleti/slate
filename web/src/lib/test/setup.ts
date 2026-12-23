// Runs before each test file. A browser marks an animation's `finished` as
// handled when it's canceled (Web Animations, "cancel an animation"); happy-dom
// doesn't, so an app taken down with a toast or a group still moving fails the
// run, now and then, on a busy machine.
if (typeof Element !== 'undefined' && 'animate' in Element.prototype) {
  const animate = Element.prototype.animate;
  Element.prototype.animate = function (this: Element, ...args: Parameters<typeof animate>) {
    const animation = animate.apply(this, args);
    animation.finished.catch(() => {});
    return animation;
  };
}
