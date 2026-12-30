/** An address that the computer gave out for one thing. Any other is `null`. */
export function ticket(url: string | null | undefined): string | null {
  if (!url) return null;
  try {
    const { origin, pathname, search } = new URL(url, location.href);
    return origin === location.origin && pathname.startsWith("/t/") ? pathname + search : null;
  } catch {
    return null;
  }
}
