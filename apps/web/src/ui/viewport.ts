/**
 * Some browsers lay the keyboard over the page instead of making room for it.
 * The visible height is then only known here.
 */
export function followKeyboard(): void {
  const view = window.visualViewport;
  if (!view) return;
  const fit = () => {
    // Zoomed in, the visible part is small for another reason.
    const covered = view.scale === 1 && innerHeight - view.height > 80;
    document.body.style.height = covered ? `${view.height}px` : "";
    if (covered) scrollTo(0, 0);
  };
  view.addEventListener("resize", fit);
  view.addEventListener("scroll", fit);
}
