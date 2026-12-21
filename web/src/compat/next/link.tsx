/**
 * Cratearr compat shim for `next/link`. Renders an <a> and navigates through
 * the router shim, so route events fire for link clicks too.
 * Supports object hrefs and `legacyBehavior` (the child gets href + onClick).
 */
import Router from 'next/router';
import React, { cloneElement, forwardRef, isValidElement } from 'react';
import { formatUrl, type Url } from './url';

export interface LinkProps extends Omit<
  React.AnchorHTMLAttributes<HTMLAnchorElement>,
  'href'
> {
  href: Url;
  as?: Url;
  replace?: boolean;
  scroll?: boolean;
  shallow?: boolean;
  passHref?: boolean;
  prefetch?: boolean;
  legacyBehavior?: boolean;
}

type ClickHandler = (e: React.MouseEvent<HTMLAnchorElement>) => void;

const isExternal = (href: string) => /^([a-z][a-z0-9+.-]*:|\/\/)/i.test(href);

const Link = forwardRef<HTMLAnchorElement, LinkProps>(function Link(
  {
    href,
    as,
    replace,
    scroll,
    shallow: _shallow,
    passHref: _passHref,
    prefetch: _prefetch,
    legacyBehavior,
    children,
    onClick,
    ...rest
  },
  ref
) {
  const to = formatUrl(as ?? href);

  const handleClick =
    (own?: ClickHandler): ClickHandler =>
    (e) => {
      own?.(e);
      const target = e.currentTarget.getAttribute('target');
      if (
        e.defaultPrevented ||
        isExternal(to) ||
        (target && target !== '_self') ||
        e.button !== 0 ||
        e.metaKey ||
        e.ctrlKey ||
        e.shiftKey ||
        e.altKey
      ) {
        return;
      }
      e.preventDefault();
      void Router[replace ? 'replace' : 'push'](to, undefined, { scroll });
    };

  if (legacyBehavior && isValidElement<{ onClick?: ClickHandler }>(children)) {
    return cloneElement(children, {
      href: to,
      onClick: handleClick(children.props.onClick),
    } as { onClick: ClickHandler });
  }

  return (
    <a ref={ref} href={to} onClick={handleClick(onClick)} {...rest}>
      {children}
    </a>
  );
});

export default Link;
