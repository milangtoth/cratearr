/**
 * Cratearr compat shim for `next/head`: applies <title> to document.title.
 * Other head elements (meta/link) are static in index.html.
 */
import React, { useEffect } from 'react';

function findTitle(node: React.ReactNode): string | undefined {
  let title: string | undefined;
  React.Children.forEach(node, (child) => {
    if (title || !React.isValidElement(child)) return;
    const el = child as React.ReactElement<{ children?: React.ReactNode }>;
    if (el.type === 'title') {
      const c = el.props.children;
      title = Array.isArray(c) ? c.join('') : String(c ?? '');
    } else if (el.props?.children) {
      title = findTitle(el.props.children);
    }
  });
  return title;
}

export default function Head({ children }: { children?: React.ReactNode }) {
  const title = findTitle(children);
  useEffect(() => {
    if (title) document.title = title;
  }, [title]);
  return null;
}
