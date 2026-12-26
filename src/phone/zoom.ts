/** Pinching only enlarges a file being previewed, never the app around it. */
export function allowZoom(on: boolean) {
  const most = on ? 5 : 1;
  document
    .querySelector('meta[name="viewport"]')
    ?.setAttribute("content", `width=device-width, initial-scale=1, maximum-scale=${most}`);
}
