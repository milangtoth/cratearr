// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/RequestButton/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Button from '@app/components/Common/Button';
import RequestModal from '@app/components/RequestModal';
import { Permission, useUser } from '@app/hooks/useUser';
import globalMessages from '@app/i18n/globalMessages';
import type { AlbumSummary } from '@app/types/music';
import { ArrowDownTrayIcon } from '@heroicons/react/24/outline';
import { useState } from 'react';
import { useIntl } from 'react-intl';

interface RequestButtonProps {
  artist: { id: string; name: string };
  /** On an album's page */
  album?: AlbumSummary;
}

const RequestButton = ({ artist, album }: RequestButtonProps) => {
  const intl = useIntl();
  const { hasPermission } = useUser();
  const [isOpen, setIsOpen] = useState(false);

  const permissions = [Permission.REQUEST, Permission.REQUEST_MOVIE];
  if (!album) {
    permissions.push(Permission.REQUEST_TV);
  }
  if (!hasPermission(permissions, { type: 'or' })) {
    return null;
  }
  return (
    <>
      <RequestModal
        show={isOpen}
        artist={artist}
        album={album}
        onComplete={() => setIsOpen(false)}
        onCancel={() => setIsOpen(false)}
      />
      <Button buttonType="primary" onClick={() => setIsOpen(true)}>
        <ArrowDownTrayIcon />
        <span>{intl.formatMessage(globalMessages.request)}</span>
      </Button>
    </>
  );
};

export default RequestButton;
