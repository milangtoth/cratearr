// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/RequestCard/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Spinner from '@app/assets/spinner.svg';
import Button from '@app/components/Common/Button';
import CachedImage from '@app/components/Common/CachedImage';
import { RequestedMusic } from '@app/components/RequestList/RequestItem';
import { RequestStatusBadge } from '@app/components/StatusBadge';
import useRequestActions from '@app/hooks/useRequestActions';
import { Permission, useUser } from '@app/hooks/useUser';
import globalMessages from '@app/i18n/globalMessages';
import type { MusicRequest } from '@app/types/request';
import { withProperties } from '@app/utils/typeHelpers';
import { CheckIcon, UserIcon, XMarkIcon } from '@heroicons/react/24/solid';
import { MediaRequestStatus } from '@server/constants/media';
import Link from 'next/link';
import { useIntl } from 'react-intl';

const RequestCardPlaceholder = () => (
  <div className="relative h-36 w-72 animate-pulse rounded-xl bg-gray-700 p-4 sm:w-96" />
);

interface RequestCardProps {
  request: MusicRequest;
  onChange: () => void;
}

const RequestCard = ({ request, onChange }: RequestCardProps) => {
  const intl = useIntl();
  const { hasPermission } = useUser();
  const { running, run } = useRequestActions(request, onChange);
  const { artist, requestedBy } = request;
  const image = request.albums[0]?.image ?? artist.image;

  return (
    <div
      className="relative flex h-36 w-72 overflow-hidden rounded-xl bg-gray-800 p-4 text-gray-400 shadow ring-1 ring-gray-700 sm:w-96"
      data-testid="request-card"
    >
      <div className="flex min-w-0 flex-1 flex-col pr-4">
        <Link
          href={`/artist/${artist.musicId}`}
          className="truncate text-base font-bold text-white hover:underline sm:text-lg"
        >
          {artist.title}
        </Link>
        <Link
          href={`/users/${requestedBy.id}`}
          className="truncate text-sm font-semibold hover:text-white hover:underline"
        >
          {requestedBy.displayName}
        </Link>
        <div className="hide-scrollbar mt-1 flex flex-nowrap overflow-x-scroll">
          <RequestedMusic request={request} />
        </div>
        <div className="flex flex-1 items-end space-x-2">
          {request.status === MediaRequestStatus.PENDING &&
          hasPermission(Permission.MANAGE_REQUESTS) ? (
            <>
              <Button
                buttonType="success"
                buttonSize="sm"
                onClick={() => run('approve')}
                disabled={running !== null}
              >
                {running === 'approve' ? <Spinner /> : <CheckIcon />}
                <span>{intl.formatMessage(globalMessages.approve)}</span>
              </Button>
              <Button
                buttonType="danger"
                buttonSize="sm"
                onClick={() => run('decline')}
                disabled={running !== null}
              >
                {running === 'decline' ? <Spinner /> : <XMarkIcon />}
                <span>{intl.formatMessage(globalMessages.decline)}</span>
              </Button>
            </>
          ) : (
            <RequestStatusBadge request={request} />
          )}
        </div>
      </div>
      <Link
        href={`/artist/${artist.musicId}`}
        className="relative aspect-square h-full flex-shrink-0 overflow-hidden rounded-md bg-gray-900"
      >
        {image ? (
          <CachedImage
            type="music"
            src={image}
            alt=""
            style={{ width: '100%', height: '100%', objectFit: 'cover' }}
            fill
          />
        ) : (
          <UserIcon className="absolute inset-0 m-auto h-1/3 text-gray-600" />
        )}
      </Link>
    </div>
  );
};

export default withProperties(RequestCard, {
  Placeholder: RequestCardPlaceholder,
});
