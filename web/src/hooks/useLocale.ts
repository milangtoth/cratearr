// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/hooks/useLocale.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import type { LanguageContextProps } from '@app/context/LanguageContext';
import { LanguageContext } from '@app/context/LanguageContext';
import { useContext } from 'react';

const useLocale = (): Omit<LanguageContextProps, 'children'> => {
  const languageContext = useContext(LanguageContext);

  return languageContext;
};

export default useLocale;
