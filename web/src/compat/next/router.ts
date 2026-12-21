/**
 * Cratearr compat shim for `next/router` on top of react-router.
 * Implements the surface Seerr's copied code uses: query, pathname, asPath,
 * push, replace, back, reload, basePath, events.
 * `RouterBridge` must be mounted once, inside the react-router provider.
 */
import { useEffect, useLayoutEffect, useMemo } from 'react';
import {
  matchPath,
  useLocation,
  useNavigate,
  type NavigateFunction,
} from 'react-router';
import {
  formatUrl,
  resolveUrl,
  searchToQuery,
  type Query,
  type Url,
} from './url';

type Handler = (url: string, opts: { shallow: boolean }) => void;
type EventName =
  | 'routeChangeStart'
  | 'routeChangeComplete'
  | 'routeChangeError';

interface TransitionOptions {
  shallow?: boolean;
  scroll?: boolean;
}

const handlers: Record<EventName, Set<Handler>> = {
  routeChangeStart: new Set(),
  routeChangeComplete: new Set(),
  routeChangeError: new Set(),
};

export const events = {
  on: (event: EventName, handler: Handler): void => {
    handlers[event].add(handler);
  },
  off: (event: EventName, handler: Handler): void => {
    handlers[event].delete(handler);
  },
  emit: (event: EventName, url: string): void => {
    handlers[event].forEach((handler) => handler(url, { shallow: false }));
  },
};

export interface NextRouter {
  query: Query;
  /** Route pattern in Next syntax, e.g. `/artist/[artistId]`. */
  pathname: string;
  asPath: string;
  basePath: string;
  isReady: boolean;
  push: (url: Url, as?: Url, options?: TransitionOptions) => Promise<boolean>;
  replace: (
    url: Url,
    as?: Url,
    options?: TransitionOptions
  ) => Promise<boolean>;
  back: () => void;
  reload: () => void;
  events: typeof events;
}

export interface RoutePattern {
  /** Next syntax: `/artist/[artistId]` */
  next: string;
  /** react-router syntax: `/artist/:artistId` */
  path: string;
}

let routePatterns: RoutePattern[] = [];

/** Static segments win over dynamic ones, as in Next. */
export const setRoutePatterns = (patterns: RoutePattern[]): void => {
  const dynamicSegments = (p: string) => p.split(':').length;
  routePatterns = [...patterns].sort(
    (a, b) => dynamicSegments(a.path) - dynamicSegments(b.path)
  );
};

export const matchRoute = (
  pathname: string
): { pattern: string; params: Query } => {
  for (const { next, path } of routePatterns) {
    const match = matchPath(path, pathname);
    if (match) {
      return { pattern: next, params: match.params as Query };
    }
  }
  return { pattern: '/404', params: {} };
};

let navigate: NavigateFunction | null = null;

const go = (
  url: Url,
  as: Url | undefined,
  replace: boolean,
  options?: TransitionOptions
): Promise<boolean> => {
  const to = resolveUrl(formatUrl(as ?? url), window.location.pathname);

  if (/^[a-z][a-z0-9+.-]*:/i.test(to)) {
    window.location.assign(to);
    return Promise.resolve(true);
  }

  events.emit('routeChangeStart', to);
  void navigate?.(to, { replace });
  if (options?.scroll !== false) {
    window.scrollTo(0, 0);
  }
  return Promise.resolve(true);
};

const actions = {
  basePath: '',
  isReady: true,
  events,
  push: (url: Url, as?: Url, options?: TransitionOptions) =>
    go(url, as, false, options),
  replace: (url: Url, as?: Url, options?: TransitionOptions) =>
    go(url, as, true, options),
  back: () => window.history.back(),
  reload: () => window.location.reload(),
};

export const useRouter = (): NextRouter => {
  const { pathname, search, hash } = useLocation();

  return useMemo(() => {
    const { pattern, params } = matchRoute(pathname);
    return {
      ...actions,
      query: { ...searchToQuery(search), ...params },
      pathname: pattern,
      asPath: pathname + search + hash,
    };
  }, [pathname, search, hash]);
};

export const RouterBridge = (): null => {
  const navigateFn = useNavigate();
  const location = useLocation();

  useLayoutEffect(() => {
    navigate = navigateFn;
  }, [navigateFn]);

  useEffect(() => {
    // Components subscribe again when the route changes. Wait for that, or
    // they miss this event and the loading bar never ends.
    const timer = setTimeout(() =>
      events.emit('routeChangeComplete', location.pathname + location.search)
    );
    return () => clearTimeout(timer);
  }, [location]);

  return null;
};

const Router = actions;

export default Router;
