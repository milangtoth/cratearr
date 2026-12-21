// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/pages/settings/notifications/ntfy.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import SettingsLayout from '@app/components/Settings/SettingsLayout';
import SettingsNtfy from '@app/components/Settings/SettingsNtfy';
import useRouteGuard from '@app/hooks/useRouteGuard';
import { Permission } from '@app/hooks/useUser';
import type { NextPage } from 'next';

const NotificationsPage: NextPage = () => {
  useRouteGuard(Permission.ADMIN);
  return (
    <SettingsLayout>
      <SettingsNtfy />
    </SettingsLayout>
  );
};

export default NotificationsPage;
