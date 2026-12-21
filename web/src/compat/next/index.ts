/** Cratearr compat shim for types imported from `next`. */
import type React from 'react';

export type NextPage<P = object> = React.FC<P>;
