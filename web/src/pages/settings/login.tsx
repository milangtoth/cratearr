import SettingsLayout from '@app/components/Settings/SettingsLayout';
import SettingsLogin from '@app/components/Settings/SettingsLogin';
import useRouteGuard from '@app/hooks/useRouteGuard';
import { Permission } from '@app/hooks/useUser';
import type { NextPage } from 'next';

const LoginSettingsPage: NextPage = () => {
  useRouteGuard(Permission.ADMIN);
  return (
    <SettingsLayout>
      <SettingsLogin />
    </SettingsLayout>
  );
};

export default LoginSettingsPage;
