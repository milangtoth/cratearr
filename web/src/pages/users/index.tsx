// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/pages/users/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import UserList from '@app/components/UserList';
import useRouteGuard from '@app/hooks/useRouteGuard';
import { Permission } from '@app/hooks/useUser';
import type { NextPage } from 'next';

const UsersPage: NextPage = () => {
  useRouteGuard(Permission.MANAGE_USERS);
  return <UserList />;
};

export default UsersPage;
