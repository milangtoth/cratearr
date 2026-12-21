// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/utils/polyfillIntl.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import { shouldPolyfill as shouldPolyfillLocale } from '@formatjs/intl-locale/should-polyfill.js';

const polyfillLocale = async () => {
  if (shouldPolyfillLocale()) {
    await import('@formatjs/intl-locale/polyfill.js');
  }
};

export const polyfillIntl = async () => {
  await polyfillLocale();
};
