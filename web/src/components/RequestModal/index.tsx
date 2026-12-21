// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/RequestModal/TvRequestModal.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Alert from '@app/components/Common/Alert';
import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import Modal from '@app/components/Common/Modal';
import AdvancedRequester from '@app/components/RequestModal/AdvancedRequester';
import StatusBadge from '@app/components/StatusBadge';
import useToasts from '@app/hooks/useToasts';
import { Permission, useUser } from '@app/hooks/useUser';
import globalMessages from '@app/i18n/globalMessages';
import type { AlbumSummary } from '@app/types/music';
import type { Monitor, MusicRequest, RequestOptions } from '@app/types/request';
import { groupAlbums, groupMessages } from '@app/utils/albumGroups';
import defineMessages from '@app/utils/defineMessages';
import { isOpen as canRequest } from '@app/utils/downloads';
import { Transition } from '@headlessui/react';
import { MediaRequestStatus, MediaStatus } from '@server/constants/media';
import axios from 'axios';
import { useState } from 'react';
import { useIntl } from 'react-intl';
import useSWR, { mutate } from 'swr';

const messages = defineMessages('components.RequestModal', {
  requesttitle: 'Request Music',
  edittitle: 'Edit Request',
  albumby: '{album} by {artist}',
  requestall: 'All albums',
  requestallTip: 'Everything released so far, and new releases.',
  requestfuture: 'Future albums only',
  requestfutureTip: 'Only new releases from now on.',
  requestselected: 'Selected albums',
  requestselectedTip: 'Only the albums you choose.',
  requestcount:
    'Request {count, plural, =0 {Albums} one {# Album} other {# Albums}}',
  autoapproval: 'This request will be approved automatically.',
  requestsent: '<strong>{title}</strong> requested.',
  requestpending: '<strong>{title}</strong> requested. It waits for approval.',
  requestedited: 'Request edited successfully.',
  albumserror: "The albums can't be loaded right now.",
  noalbums: 'No albums found.',
});

export interface RequestModalProps {
  show: boolean;
  artist: { id: string; name: string };
  /** Requests this album, without a choice */
  album?: AlbumSummary;
  editRequest?: MusicRequest;
  onComplete: () => void;
  onCancel: () => void;
}

const optionsOf = (request?: MusicRequest): RequestOptions =>
  request?.options ?? {};

/** What was requested changes the badges of everything on the page. */
const refreshMusic = () =>
  mutate(
    (key) =>
      typeof key === 'string' &&
      /^\/api\/v1\/(artist|album|request|user\/\d+\/requests)/.test(key)
  );

const RequestForm = ({
  artist,
  album,
  editRequest,
  onComplete,
  onCancel,
}: Omit<RequestModalProps, 'show'>) => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const { user, hasPermission } = useUser();
  const may = (...permissions: Permission[]) =>
    hasPermission(permissions, { type: 'or' });
  // An admin who edits a request does so for its requester.
  const mayArtist =
    !!editRequest || may(Permission.REQUEST, Permission.REQUEST_TV);
  const mayAlbums =
    !!editRequest || may(Permission.REQUEST, Permission.REQUEST_MOVIE);

  const [monitor, setMonitor] = useState<Monitor>(
    editRequest ? editRequest.monitor : album || !mayArtist ? null : 'all'
  );
  const [chosen, setChosen] = useState<string[]>(album ? [album.id] : []);
  const [removed, setRemoved] = useState<string[]>([]);
  const [options, setOptions] = useState(optionsOf(editRequest));
  const [userId, setUserId] = useState<number>();
  const [isUpdating, setIsUpdating] = useState(false);

  const { data: discography, error } = useSWR<AlbumSummary[]>(
    album ? null : `/api/v1/artist/${artist.id}/albums`
  );

  const isInRequest = (id: string) =>
    !!editRequest?.albums.some(({ musicIds }) => musicIds.includes(id));
  const isChosen = (id: string) =>
    chosen.includes(id) || (isInRequest(id) && !removed.includes(id));
  const toggle = (id: string) => {
    const [list, setList] = isInRequest(id)
      ? [removed, setRemoved]
      : [chosen, setChosen];
    setList(
      list.includes(id) ? list.filter((other) => other !== id) : [...list, id]
    );
  };
  // Albums of the request that the discography does not have
  const extra = (editRequest?.albums ?? []).filter(
    ({ musicIds }) =>
      !!discography && !discography.some(({ id }) => musicIds.includes(id))
  );
  const albumIds = album
    ? [album.id]
    : [
        ...(discography ?? []).map(({ id }) => id).filter(isChosen),
        ...extra
          .map(({ musicId }) => musicId)
          .filter((id) => !removed.includes(id)),
      ];

  const autoApproves = may(
    Permission.MANAGE_REQUESTS,
    Permission.AUTO_APPROVE,
    monitor ? Permission.AUTO_APPROVE_TV : Permission.AUTO_APPROVE_MOVIE
  );
  const title = album?.title ?? artist.name;

  const submit = async () => {
    setIsUpdating(true);
    const body = {
      artistId: artist.id,
      monitor,
      albumIds: monitor ? [] : albumIds,
      userId,
      ...options,
    };
    try {
      if (editRequest) {
        await axios.put(`/api/v1/request/${editRequest.id}`, body);
      } else {
        const { data } = await axios.post<MusicRequest>(
          '/api/v1/request',
          body
        );
        const isPending = data.status === MediaRequestStatus.PENDING;
        addToast(
          <span>
            {intl.formatMessage(
              isPending ? messages.requestpending : messages.requestsent,
              {
                title,
                strong: (msg: React.ReactNode) => <strong>{msg}</strong>,
              }
            )}
          </span>,
          { appearance: 'success', autoDismiss: true }
        );
      }
      if (editRequest) {
        addToast(intl.formatMessage(messages.requestedited), {
          appearance: 'success',
          autoDismiss: true,
        });
      }
      refreshMusic();
      onComplete();
    } catch (e) {
      const message = axios.isAxiosError(e) && e.response?.data?.message;
      addToast(message || intl.formatMessage(globalMessages.error), {
        appearance: 'error',
        autoDismiss: true,
      });
      setIsUpdating(false);
    }
  };

  const artistChoices = [
    {
      value: 'all' as const,
      label: messages.requestall,
      tip: messages.requestallTip,
    },
    {
      value: 'future' as const,
      label: messages.requestfuture,
      tip: messages.requestfutureTip,
    },
  ];
  const albumChoice = {
    value: null,
    label: messages.requestselected,
    tip: messages.requestselectedTip,
  };
  const choices = [
    ...(mayArtist ? artistChoices : []),
    ...(mayAlbums ? [albumChoice] : []),
  ];

  const row = (
    id: string,
    name: string,
    date: string | null,
    status?: MediaStatus
  ) => {
    // Deleted music can be requested again.
    const isOpen = canRequest({ status }) || isInRequest(id);
    return (
      <li key={id}>
        <label
          className={`flex items-center px-4 py-2 text-sm ${
            isOpen ? 'cursor-pointer hover:bg-gray-700/50' : 'opacity-60'
          }`}
        >
          <input
            type="checkbox"
            className="mr-3"
            checked={isOpen && isChosen(id)}
            disabled={!isOpen}
            onChange={() => toggle(id)}
          />
          <span className="min-w-0 flex-1 truncate text-gray-100">{name}</span>
          {status !== undefined &&
            status !== MediaStatus.UNKNOWN &&
            (!isOpen || status === MediaStatus.DELETED) && (
              <StatusBadge status={status} />
            )}
          <span className="ml-4 w-10 text-right font-normal text-gray-400">
            {date?.slice(0, 4)}
          </span>
        </label>
      </li>
    );
  };

  return (
    <Modal
      backgroundClickable
      onCancel={onCancel}
      onOk={submit}
      title={intl.formatMessage(
        editRequest ? messages.edittitle : messages.requesttitle
      )}
      subTitle={
        album
          ? intl.formatMessage(messages.albumby, {
              album: album.title,
              artist: artist.name,
            })
          : artist.name
      }
      okText={
        isUpdating
          ? intl.formatMessage(globalMessages.requesting)
          : editRequest
            ? intl.formatMessage(globalMessages.save)
            : !monitor && !album
              ? intl.formatMessage(messages.requestcount, {
                  count: albumIds.length,
                })
              : intl.formatMessage(globalMessages.request)
      }
      okDisabled={isUpdating || (!monitor && albumIds.length === 0)}
    >
      {autoApproves && !editRequest && (
        <div className="mt-6">
          <Alert
            title={intl.formatMessage(messages.autoapproval)}
            type="info"
          />
        </div>
      )}
      {!album && (
        <fieldset className="mt-4 space-y-2">
          {choices.map((choice) => (
            <label
              key={String(choice.value)}
              className={`grid cursor-pointer grid-cols-[auto_1fr] rounded-md border px-4 py-3 ${
                monitor === choice.value
                  ? 'border-indigo-500 bg-indigo-500/10'
                  : 'border-gray-700 hover:border-gray-500'
              }`}
            >
              <input
                type="radio"
                name="monitor"
                className="mr-3 mt-1"
                checked={monitor === choice.value}
                onChange={() => setMonitor(choice.value)}
              />
              <span className="font-medium text-gray-100">
                {intl.formatMessage(choice.label)}
              </span>
              <span className="col-start-2 text-sm font-normal text-gray-400">
                {intl.formatMessage(choice.tip)}
              </span>
            </label>
          ))}
        </fieldset>
      )}
      {!album && !monitor && (
        <div className="mt-4 max-h-96 overflow-y-auto rounded-md border border-gray-700 bg-gray-900">
          {!discography && !error && <LoadingSpinner />}
          {(error || discography?.length === 0) && (
            <p className="p-4 text-sm text-gray-400">
              {intl.formatMessage(
                error ? messages.albumserror : messages.noalbums
              )}
            </p>
          )}
          {extra.length > 0 && (
            <ul>
              {extra.map(({ musicId, title, releaseDate }) =>
                row(musicId, title, releaseDate)
              )}
            </ul>
          )}
          {groupAlbums(discography ?? []).map(({ group, members }) => (
            <section key={group}>
              <h4 className="sticky top-0 bg-gray-800 px-4 py-1 text-xs font-semibold uppercase tracking-wider text-gray-400">
                {intl.formatMessage(groupMessages[group])}
              </h4>
              <ul>
                {members.map((member) =>
                  row(
                    member.id,
                    member.title,
                    member.releaseDate,
                    member.status
                  )
                )}
              </ul>
            </section>
          ))}
        </div>
      )}
      <AdvancedRequester
        options={options}
        onChange={setOptions}
        userId={userId ?? user?.id}
        onUserChange={editRequest ? undefined : setUserId}
      />
    </Modal>
  );
};

const RequestModal = ({ show, ...props }: RequestModalProps) => (
  <Transition
    as="div"
    enter="transition-opacity duration-300"
    enterFrom="opacity-0"
    enterTo="opacity-100"
    leave="transition-opacity duration-300"
    leaveFrom="opacity-100"
    leaveTo="opacity-0"
    show={show}
  >
    <RequestForm {...props} />
  </Transition>
);

export default RequestModal;
