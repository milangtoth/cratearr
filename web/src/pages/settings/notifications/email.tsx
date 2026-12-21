// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/pages/settings/notifications/email.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import NotificationsEmail from '@app/components/Settings/Notifications/NotificationsEmail';
import SettingsLayout from '@app/components/Settings/SettingsLayout';
import SettingsNotifications from '@app/components/Settings/SettingsNotifications';
import useRouteGuard from '@app/hooks/useRouteGuard';
import { Permission } from '@app/hooks/useUser';
import type { NextPage } from 'next';

const NotificationsPage: NextPage = () => {
  useRouteGuard(Permission.ADMIN);
  return (
    <SettingsLayout>
      <SettingsNotifications>
        <NotificationsEmail />
      </SettingsNotifications>
    </SettingsLayout>
  );
};

export default NotificationsPage;
