/**
 * File-based routes over src/pages, using Next's naming (`[param]`, `index`),
 * so pages copied from Seerr keep their paths without a hand-written table.
 */
import { setRoutePatterns } from 'next/router';
import { lazy, type ComponentType } from 'react';

const modules = import.meta.glob<{ default: ComponentType }>([
  './pages/**/*.tsx',
  '!./pages/{404,_error}.tsx',
]);

export const pageRoutes = Object.entries(modules).map(([file, load]) => {
  const next =
    file
      .replace(/^\.\/pages/, '')
      .replace(/\.tsx$/, '')
      .replace(/\/index$/, '') || '/';
  return {
    next,
    path: next.replace(/\[([^\]]+)\]/g, ':$1'),
    Component: lazy(load),
  };
});

setRoutePatterns(pageRoutes);
