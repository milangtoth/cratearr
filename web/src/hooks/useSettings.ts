// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/hooks/useSettings.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import type { SettingsContextProps } from '@app/context/SettingsContext';
import { SettingsContext } from '@app/context/SettingsContext';
import { useContext } from 'react';

const useSettings = (): SettingsContextProps => {
  const settings = useContext(SettingsContext);

  return settings;
};

export default useSettings;
