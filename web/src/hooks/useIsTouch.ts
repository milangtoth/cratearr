// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/hooks/useIsTouch.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import { InteractionContext } from '@app/context/InteractionContext';
import { useContext } from 'react';

export const useIsTouch = (): boolean => {
  const { isTouch } = useContext(InteractionContext);
  return isTouch ?? false;
};
