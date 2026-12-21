// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/RequestModal/AdvancedRequester/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import { Permission, useUser, type User } from '@app/hooks/useUser';
import globalMessages from '@app/i18n/globalMessages';
import type {
  LidarrOptions,
  LidarrServer,
  RequestOptions,
} from '@app/types/request';
import defineMessages from '@app/utils/defineMessages';
import { useIntl } from 'react-intl';
import Select from 'react-select';
import useSWR from 'swr';

const messages = defineMessages('components.RequestModal.AdvancedRequester', {
  advancedoptions: 'Advanced',
  destinationserver: 'Destination Server',
  qualityprofile: 'Quality Profile',
  metadataprofile: 'Metadata Profile',
  rootfolder: 'Root Folder',
  default: '{name} (Default)',
  requestas: 'Request As',
  tags: 'Tags',
  selecttags: 'Select tags',
  notagoptions: 'No tags.',
  unavailable: "Lidarr can't be reached, so its defaults will be used.",
});

interface AdvancedRequesterProps {
  options: RequestOptions;
  onChange: (options: RequestOptions) => void;
  /** Left out when the requester can't change, as in an edit */
  userId?: number;
  onUserChange?: (id: number) => void;
}

const AdvancedRequester = ({
  options,
  onChange,
  userId,
  onUserChange,
}: AdvancedRequesterProps) => {
  const intl = useIntl();
  const { hasPermission } = useUser();
  const choosesOptions = hasPermission(
    [Permission.REQUEST_ADVANCED, Permission.MANAGE_REQUESTS],
    { type: 'or' }
  );
  const { data: servers } = useSWR<LidarrServer[]>(
    choosesOptions ? '/api/v1/service/lidarr' : null
  );
  const server =
    servers?.find((candidate) => candidate.id === options.serverId) ??
    servers?.find((candidate) => candidate.isDefault);
  const { data, error } = useSWR<LidarrOptions>(
    server ? `/api/v1/service/lidarr/${server.id}` : null
  );
  const { data: users } = useSWR<{ results: User[] }>(
    onUserChange && hasPermission(Permission.MANAGE_USERS)
      ? '/api/v1/user?take=100&sort=displayname'
      : null
  );
  const showsUsers = !!onUserChange && (users?.results.length ?? 0) > 1;

  if (!server && !showsUsers) {
    return null;
  }

  const select = (
    id: string,
    label: string,
    value: string | number | null | undefined,
    choices: { value: string | number; label: string }[],
    standard: string | number | null | undefined,
    onSelect: (value: string | null) => void
  ) =>
    choices.length > 1 && (
      <div className="mb-3 w-full md:w-1/2 md:px-2" key={id}>
        <label htmlFor={id}>{label}</label>
        <select
          id={id}
          value={value ?? standard ?? ''}
          onChange={(e) => {
            const chosen = e.target.value;
            onSelect(chosen === String(standard) ? null : chosen);
          }}
          className="border-gray-700 bg-gray-800"
        >
          {choices.map((choice) => (
            <option key={choice.value} value={choice.value}>
              {choice.value === standard
                ? intl.formatMessage(messages.default, { name: choice.label })
                : choice.label}
            </option>
          ))}
        </select>
      </div>
    );
  const number = (value: string | null) =>
    value === null ? null : Number(value);
  const named = (items: { id: number; name: string }[] = []) =>
    items.map((item) => ({ value: item.id, label: item.name }));
  const tags = (data?.tags ?? []).map((tag) => ({
    value: tag.id,
    label: tag.label,
  }));
  const chosenTags = options.tags ?? server?.activeTags ?? [];

  return (
    <div className="mt-6">
      <div className="mb-2 flex items-center text-lg font-semibold">
        {intl.formatMessage(messages.advancedoptions)}
      </div>
      <div className="rounded-md">
        {server && error && !data && (
          <p className="mb-3 text-sm text-gray-400">
            {intl.formatMessage(messages.unavailable)}
          </p>
        )}
        <div className="flex flex-col md:-mx-2 md:flex-row md:flex-wrap">
          {server && (
            <>
              {select(
                'server',
                intl.formatMessage(messages.destinationserver),
                server.id,
                named(servers),
                servers?.find((candidate) => candidate.isDefault)?.id,
                // The other options belong to the old server.
                (value) => onChange({ serverId: number(value) })
              )}
              {select(
                'profile',
                intl.formatMessage(messages.qualityprofile),
                options.profileId,
                named(data?.profiles),
                server.activeProfileId,
                (value) => onChange({ ...options, profileId: number(value) })
              )}
              {select(
                'metadataProfile',
                intl.formatMessage(messages.metadataprofile),
                options.metadataProfileId,
                named(data?.metadataProfiles),
                server.activeMetadataProfileId,
                (value) =>
                  onChange({ ...options, metadataProfileId: number(value) })
              )}
              {select(
                'folder',
                intl.formatMessage(messages.rootfolder),
                options.rootFolder,
                (data?.rootFolders ?? []).map(({ path }) => ({
                  value: path,
                  label: path,
                })),
                server.activeDirectory,
                (value) => onChange({ ...options, rootFolder: value })
              )}
            </>
          )}
          {showsUsers &&
            select(
              'requestAs',
              intl.formatMessage(messages.requestas),
              userId,
              (users?.results ?? []).map((user) => ({
                value: user.id,
                label: user.displayName,
              })),
              undefined,
              (value) => value && onUserChange?.(Number(value))
            )}
        </div>
        {tags.length > 0 && (
          <div className="mb-2">
            <label htmlFor="tags">{intl.formatMessage(messages.tags)}</label>
            <Select
              inputId="tags"
              options={tags}
              isMulti
              placeholder={intl.formatMessage(
                data ? messages.selecttags : globalMessages.loading
              )}
              className="react-select-container react-select-container-dark"
              classNamePrefix="react-select"
              value={tags.filter((tag) => chosenTags.includes(tag.value))}
              onChange={(value) =>
                onChange({ ...options, tags: value.map((tag) => tag.value) })
              }
              noOptionsMessage={() => intl.formatMessage(messages.notagoptions)}
            />
          </div>
        )}
      </div>
    </div>
  );
};

export default AdvancedRequester;
