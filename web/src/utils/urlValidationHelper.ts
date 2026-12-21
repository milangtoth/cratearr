// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/utils/urlValidationHelper.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

export function isValidURL(value: unknown) {
  try {
    let url: URL;
    if (value === undefined || value === null || value === '') {
      return true;
    } else if (typeof value === 'string') {
      url = new URL(value);
    } else if (value instanceof URL) {
      url = value;
    } else {
      return false;
    }
    return url.protocol === 'http:' || url.protocol === 'https:';
  } catch {
    return false;
  }
}
