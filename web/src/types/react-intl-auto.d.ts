// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/types/react-intl-auto.d.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import type { MessageDescriptor } from 'react-intl';

declare module 'react-intl' {
  interface ExtractableMessage {
    [key: string]: string;
  }

  export function defineMessages<T extends ExtractableMessage>(
    messages: T
  ): { [K in keyof T]: MessageDescriptor };
}
