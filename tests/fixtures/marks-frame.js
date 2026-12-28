// WKUserScript for the isolated screen fixture. The workspace cannot read this DOM.
(() => {
    const target = document.querySelector("#destination");
    if (window === parent || !target) return;
    const drawn = new Set();
    addEventListener("message", event => {
        const action = event.data?.testMark;
        if (event.source !== parent || !action) return;
        if (action === "scroll") scrollTo(0, 72);
        const bounds = target.getBoundingClientRect();
        const x = bounds.left + bounds.width / 2, y = bounds.top + bounds.height / 2;
        const layer = document.querySelector("[data-mark-layer]");
        if (["draw", "area"].includes(action) && !drawn.has(action) && layer?.contains(document.elementFromPoint(x + 80, y - 40))) {
            drawn.add(action);
            const [sx, sy, ex, ey] = action === "draw" ? [250, -40, 0, 0] :
                [bounds.width / 2, bounds.height / 2, -bounds.width / 2, -bounds.height / 2];
            for (const [type, dx, dy] of [["pointerdown", sx, sy], ["pointermove", ex, ey], ["pointerup", ex, ey]]) {
                layer.dispatchEvent(new PointerEvent(type, {
                    bubbles: true, pointerId: 1, pointerType: "mouse", isPrimary: true,
                    button: 0, buttons: type === "pointerup" ? 0 : 1, clientX: x + dx, clientY: y + dy
                }));
            }
        }
        const arrow = layer?.querySelector('[data-mark-number="1"] line');
        const number = layer?.querySelector('[data-mark-number="1"] circle')?.getBoundingClientRect();
        const area = layer?.querySelector('[data-mark-number="2"] rect')?.getBoundingClientRect();
        const box = layer?.getBoundingClientRect();
        parent.postMessage({
            testMarkReply: action, x, y, inlineScriptRan: !!document.body.dataset.ran,
            fits: !!number && number.left >= 0 && number.right <= document.documentElement.clientWidth,
            viewportWidth: innerWidth,
            boxed: !!area && Math.abs(area.left - bounds.left) < 5 && Math.abs(area.right - bounds.right) < 5
                && Math.abs(area.top - bounds.top) < 5 && Math.abs(area.bottom - bounds.bottom) < 5,
            aligned: !!arrow && Math.abs(box.left + arrow.x2.baseVal.value - x) < 5
                && Math.abs(box.top + arrow.y2.baseVal.value - y) < 5 && getComputedStyle(arrow).stroke !== "none"
        }, "*");
    });
})();
