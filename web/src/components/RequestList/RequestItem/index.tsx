// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/RequestList/RequestItem/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Spinner from '@app/assets/spinner.svg';
import Badge from '@app/components/Common/Badge';
import Button from '@app/components/Common/Button';
import CachedImage from '@app/components/Common/CachedImage';
import ConfirmButton from '@app/components/Common/ConfirmButton';
import LossyBadge from '@app/components/Fallback/LossyBadge';
import StateBadge from '@app/components/Fallback/StateBadge';
import FallbackConfirm from '@app/components/RequestList/FallbackConfirm';
import MappingModal from '@app/components/RequestList/MappingModal';
import RequestModal from '@app/components/RequestModal';
import { RequestStatusBadge } from '@app/components/StatusBadge';
import useRequestActions from '@app/hooks/useRequestActions';
import useSettings from '@app/hooks/useSettings';
import { Permission, useUser, type User } from '@app/hooks/useUser';
import globalMessages from '@app/i18n/globalMessages';
import type { MusicRequest, RequestMedia } from '@app/types/request';
import defineMessages from '@app/utils/defineMessages';
import {
  ArrowDownTrayIcon,
  ArrowPathIcon,
  CheckIcon,
  LinkIcon,
  PencilIcon,
  TrashIcon,
  UserIcon,
  XMarkIcon,
} from '@heroicons/react/24/solid';
import { MediaRequestStatus } from '@server/constants/media';
import Link from 'next/link';
import { useState } from 'react';
import { FormattedRelativeTime, useIntl } from 'react-intl';

const messages = defineMessages('components.RequestList.RequestItem', {
  allalbums: 'All albums',
  futurealbums: 'Future albums',
  more: '+{count}',
  requested: 'Requested',
  modified: 'Modified',
  modifieduserdate: '{date} by {user}',
  editrequest: 'Edit Request',
  deleterequest: 'Delete Request',
  cancelRequest: 'Cancel Request',
  choosematch: 'Choose Match',
  fallbackFetch: 'Fetch via Fallback',
  fallbackFetchLabel: 'Fetch {album} via fallback',
  fallbackReview: 'Review the match',
});

const SHOWN_ALBUMS = 4;

/** What was requested, as badges */
export const RequestedMusic = ({ request }: { request: MusicRequest }) => {
  const intl = useIntl();
  if (request.monitor) {
    return (
      <Badge>
        {intl.formatMessage(
          request.monitor === 'all' ? messages.allalbums : messages.futurealbums
        )}
      </Badge>
    );
  }
  const more = request.albums.length - SHOWN_ALBUMS;
  return (
    <>
      {request.albums.slice(0, SHOWN_ALBUMS).map((album) => (
        <span key={album.id} className="mr-2">
          <Badge href={`/album/${album.musicId}`}>{album.title}</Badge>
          {album.lossy && (
            <span className="ml-1">
              <LossyBadge lossy={album.lossy} />
            </span>
          )}
        </span>
      ))}
      {more > 0 && (
        <Badge>{intl.formatMessage(messages.more, { count: more })}</Badge>
      )}
    </>
  );
};

const RelativeTime = ({ date }: { date: string }) => (
  <FormattedRelativeTime
    value={Math.floor((new Date(date).getTime() - Date.now()) / 1000)}
    updateIntervalInSeconds={1}
    numeric="auto"
  />
);

const DateAndUser = ({ date, user }: { date: string; user: User }) => {
  const intl = useIntl();
  return (
    <span className="flex truncate text-sm text-gray-300">
      {intl.formatMessage(messages.modifieduserdate, {
        date: <RelativeTime date={date} />,
        user: (
          <Link
            href={`/users/${user.id}`}
            className="group flex items-center truncate"
          >
            <span className="avatar-sm ml-1.5">
              <CachedImage
                type="avatar"
                src={user.avatar}
                alt=""
                className="avatar-sm object-cover"
                width={20}
                height={20}
              />
            </span>
            <span className="truncate text-sm font-semibold group-hover:text-white group-hover:underline">
              {user.displayName}
            </span>
          </Link>
        ),
      })}
    </span>
  );
};

interface RequestItemProps {
  request: MusicRequest;
  revalidateList: () => void;
}

const RequestItem = ({ request, revalidateList }: RequestItemProps) => {
  const intl = useIntl();
  const { user, hasPermission } = useUser();
  const [openModal, setOpenModal] = useState<'edit' | 'mapping' | null>(null);
  const [fetching, setFetching] = useState<RequestMedia | null>(null);
  const { currentSettings } = useSettings();
  const fallbackOn = currentSettings.fallbackEnabled;
  const { running, run } = useRequestActions(request, revalidateList);

  const isManager = hasPermission(Permission.MANAGE_REQUESTS);
  const isOwn = request.requestedBy.id === user?.id;
  const isPending = request.status === MediaRequestStatus.PENDING;
  const { artist, fulfillmentState } = request;
  const fetchable = fallbackOn
    ? request.albums.filter((album) => album.canFallback)
    : [];
  const withJob = fallbackOn
    ? request.albums.filter((album) => album.fallbackJob)
    : [];
  const image = request.albums[0]?.image ?? artist.image;
  const href = `/artist/${artist.musicId}`;
  const close = () => {
    setOpenModal(null);
    revalidateList();
  };

  return (
    <>
      {isPending && (
        <RequestModal
          show={openModal === 'edit'}
          artist={{ id: artist.musicId, name: artist.title }}
          editRequest={request}
          onCancel={() => setOpenModal(null)}
          onComplete={close}
        />
      )}
      {isManager && (
        <MappingModal
          show={openModal === 'mapping'}
          request={request}
          onChange={revalidateList}
          onClose={close}
        />
      )}
      {fetching && (
        <FallbackConfirm
          request={request}
          album={fetching}
          onClose={() => setFetching(null)}
          onDone={revalidateList}
        />
      )}
      <div className="relative flex w-full flex-col justify-between overflow-hidden rounded-xl bg-gray-800 py-2 text-gray-400 shadow-md ring-1 ring-gray-700 xl:min-h-28 xl:flex-row">
        <div className="relative flex w-full flex-col justify-between overflow-hidden sm:flex-row">
          <div className="flex w-full items-center overflow-hidden pl-4 pr-4 sm:pr-0 xl:w-7/12 2xl:w-2/3">
            <Link
              href={href}
              className="relative aspect-square w-16 flex-shrink-0 overflow-hidden rounded-md bg-gray-900 xl:w-20"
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
                <UserIcon className="absolute inset-0 m-auto h-1/2 text-gray-600" />
              )}
            </Link>
            <div className="flex min-w-0 flex-col justify-center overflow-hidden pl-3 xl:pl-4">
              <Link
                href={href}
                className="mr-2 min-w-0 truncate text-lg font-bold text-white hover:underline xl:text-xl"
              >
                {artist.title}
              </Link>
              <div className="hide-scrollbar mt-1 flex flex-nowrap overflow-x-scroll">
                <RequestedMusic request={request} />
              </div>
            </div>
          </div>
          <div className="ml-4 mt-4 flex w-full flex-col justify-center gap-1 overflow-hidden pr-4 text-sm sm:ml-2 sm:mt-0 xl:flex-1 xl:pr-0">
            <div className="card-field">
              <span className="card-field-name">
                {intl.formatMessage(globalMessages.status)}
              </span>
              <RequestStatusBadge request={request} />
            </div>
            <div className="card-field">
              <span className="card-field-name">
                {intl.formatMessage(messages.requested)}
              </span>
              <DateAndUser
                date={request.createdAt}
                user={request.requestedBy}
              />
            </div>
            {request.modifiedBy && (
              <div className="card-field">
                <span className="card-field-name">
                  {intl.formatMessage(messages.modified)}
                </span>
                <DateAndUser
                  date={request.updatedAt}
                  user={request.modifiedBy}
                />
              </div>
            )}
            {request.fulfillmentError && (
              <p className="whitespace-normal text-sm text-red-400">
                {request.fulfillmentError}
              </p>
            )}
            {withJob.map(({ id, title, fallbackJob }) => (
              <div key={id} className="min-w-0 text-sm">
                <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                  <StateBadge state={fallbackJob!.state} />
                  <span className="truncate">{title}</span>
                  {fallbackJob!.state === 'review' && isManager && (
                    <Link
                      href="/fallback?filter=review"
                      className="text-indigo-300 hover:underline"
                    >
                      {intl.formatMessage(messages.fallbackReview)}
                    </Link>
                  )}
                </div>
                {fallbackJob!.error && (
                  <p className="whitespace-normal break-words text-red-400">
                    {fallbackJob!.error}
                  </p>
                )}
              </div>
            ))}
          </div>
        </div>
        <div className="mt-4 flex w-full flex-col justify-center space-y-2 pl-4 pr-4 xl:mt-0 xl:w-96 xl:items-end xl:pl-0">
          {isManager && fulfillmentState === 'needs_mapping' && (
            <Button
              className="w-full"
              buttonType="primary"
              onClick={() => setOpenModal('mapping')}
            >
              <LinkIcon />
              <span>{intl.formatMessage(messages.choosematch)}</span>
            </Button>
          )}
          {isManager &&
            (request.status === MediaRequestStatus.FAILED ||
              fulfillmentState === 'retrying') && (
              <Button
                className="w-full"
                buttonType="primary"
                disabled={running !== null}
                onClick={() => run('retry')}
              >
                <ArrowPathIcon
                  className={running === 'retry' ? 'animate-spin' : ''}
                />
                <span>{intl.formatMessage(globalMessages.retry)}</span>
              </Button>
            )}
          {fetchable.map((album) => (
            <div key={album.id} className="flex w-full items-center gap-2">
              {fetchable.length > 1 && (
                <span className="min-w-0 flex-1 truncate text-sm">
                  {album.title}
                </span>
              )}
              <Button
                className={fetchable.length > 1 ? 'flex-shrink-0' : 'w-full'}
                buttonType="primary"
                aria-label={intl.formatMessage(messages.fallbackFetchLabel, {
                  album: album.title,
                })}
                onClick={() => setFetching(album)}
              >
                <ArrowDownTrayIcon />
                <span>{intl.formatMessage(messages.fallbackFetch)}</span>
              </Button>
            </div>
          ))}
          {isManager && isPending && (
            <div className="flex w-full flex-row space-x-2">
              <Button
                className="w-full"
                buttonType="success"
                onClick={() => run('approve')}
                disabled={running !== null}
              >
                {running === 'approve' ? <Spinner /> : <CheckIcon />}
                <span>{intl.formatMessage(globalMessages.approve)}</span>
              </Button>
              <Button
                className="w-full"
                buttonType="danger"
                onClick={() => run('decline')}
                disabled={running !== null}
              >
                {running === 'decline' ? <Spinner /> : <XMarkIcon />}
                <span>{intl.formatMessage(globalMessages.decline)}</span>
              </Button>
            </div>
          )}
          {isPending && (isManager || isOwn) && (
            <Button
              className="w-full"
              buttonType="primary"
              onClick={() => setOpenModal('edit')}
              disabled={running !== null}
            >
              <PencilIcon />
              <span>{intl.formatMessage(messages.editrequest)}</span>
            </Button>
          )}
          {(isManager ? !isPending || isOwn : isPending && isOwn) && (
            <ConfirmButton
              onClick={() => run('delete')}
              confirmText={intl.formatMessage(globalMessages.areyousure)}
              className="w-full"
            >
              {isPending ? <XMarkIcon /> : <TrashIcon />}
              <span>
                {intl.formatMessage(
                  isPending ? messages.cancelRequest : messages.deleterequest
                )}
              </span>
            </ConfirmButton>
          )}
        </div>
      </div>
    </>
  );
};

export default RequestItem;
