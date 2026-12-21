// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/pages/blocklist/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Blocklist from '@app/components/Blocklist';
import useRouteGuard from '@app/hooks/useRouteGuard';
import { Permission } from '@server/lib/permissions';
import type { NextPage } from 'next';

const BlocklistPage: NextPage = () => {
  useRouteGuard([Permission.MANAGE_BLOCKLIST, Permission.VIEW_BLOCKLIST], {
    type: 'or',
  });
  return <Blocklist />;
};

export default BlocklistPage;
