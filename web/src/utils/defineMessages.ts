// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/utils/defineMessages.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import { defineMessages as intlDefineMessages } from 'react-intl';

type Messages<T extends Record<string, string>> = {
  [K in keyof T]: {
    id: string;
    defaultMessage: T[K];
  };
};

export default function defineMessages<T extends Record<string, string>>(
  prefix: string,
  messages: T
): Messages<T> {
  const keys: (keyof T)[] = Object.keys(messages);
  const modifiedMessagesEntries = keys.map((key) => [
    key,
    {
      id: `${prefix}.${key as string}`,
      defaultMessage: messages[key],
    },
  ]);
  const modifiedMessages: Messages<T> = Object.fromEntries(
    modifiedMessagesEntries
  );
  return intlDefineMessages(modifiedMessages);
}
