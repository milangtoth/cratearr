/** Cratearr compat shim for `next/dynamic` (client-only, no SSR). */
import React, { Suspense, lazy } from 'react';

type Loader<P> = () => Promise<
  React.ComponentType<P> | { default: React.ComponentType<P> }
>;

export default function dynamic<P extends object>(
  loader: Loader<P>,
  opts?: { ssr?: boolean; loading?: () => React.ReactNode }
): React.ComponentType<P> {
  const Lazy = lazy(async () => {
    const mod = await loader();
    return 'default' in mod ? mod : { default: mod };
  });
  return function Dynamic(props: P) {
    return (
      <Suspense fallback={opts?.loading?.() ?? null}>
        <Lazy {...(props as P & React.JSX.IntrinsicAttributes)} />
      </Suspense>
    );
  };
}
