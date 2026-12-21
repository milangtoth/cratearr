/**
 * Cratearr compat layer for code copied from Seerr (Next.js pages router).
 * Helpers shared by the next/* shims. See docs/01-seerr-analysis.md §8.
 */
export type Query = Record<string, string | string[] | undefined>;

export interface UrlObject {
  pathname?: string | null;
  query?: Record<string, unknown> | string | null;
  hash?: string | null;
}

export type Url = string | UrlObject;

export function formatUrl(url: Url): string {
  if (typeof url === 'string') return url;
  const query: Record<string, unknown> | string | null | undefined =
    url.query && typeof url.query === 'object' ? { ...url.query } : url.query;
  // Next fills dynamic segments of the pathname from the query object
  let out = (url.pathname ?? '').replace(/\[([^\]]+)\]/g, (segment, key) => {
    if (!query || typeof query === 'string' || !(key in query)) return segment;
    const value = String(query[key]);
    delete query[key];
    return encodeURIComponent(value);
  });
  if (query) {
    const params = new URLSearchParams();
    if (typeof query === 'string') {
      out += query.startsWith('?') ? query : `?${query}`;
    } else {
      for (const [k, v] of Object.entries(query)) {
        if (v === undefined || v === null) continue;
        if (Array.isArray(v)) v.forEach((x) => params.append(k, String(x)));
        else params.append(k, String(v));
      }
      const qs = params.toString();
      if (qs) out += `?${qs}`;
    }
  }
  if (url.hash) out += url.hash.startsWith('#') ? url.hash : `#${url.hash}`;
  return out;
}

/** `?a=b` and `#x` apply to the current page, as in Next. */
export function resolveUrl(url: string, currentPathname: string): string {
  return url.startsWith('?') || url.startsWith('#')
    ? currentPathname + url
    : url;
}

export function searchToQuery(search: string): Query {
  const q: Query = {};
  new URLSearchParams(search).forEach((value, key) => {
    const prev = q[key];
    if (prev === undefined) q[key] = value;
    else q[key] = Array.isArray(prev) ? [...prev, value] : [prev, value];
  });
  return q;
}
