// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/StatusBadge/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Badge from '@app/components/Common/Badge';
import Tooltip from '@app/components/Common/Tooltip';
import globalMessages from '@app/i18n/globalMessages';
import type { Download } from '@app/types/music';
import type { MusicRequest } from '@app/types/request';
import defineMessages from '@app/utils/defineMessages';
import { MediaRequestStatus, MediaStatus } from '@server/constants/media';
import { useIntl } from 'react-intl';

const messages = defineMessages('components.StatusBadge', {
  needsMapping: 'Needs Mapping',
  waiting: 'Waiting for Lidarr',
  sending: 'Sending to Lidarr',
  queued: 'Queued',
  downloading: 'Downloading {progress}',
  importing: 'Importing',
  matching: 'Finding sources',
  review: 'Needs review',
  tagging: 'Tagging',
  warning: 'Download problem',
  timeLeft: '{time} left',
  moreDownloads: '+{count}',
});

/** Lidarr's `1.02:03:04` or `00:04:12` as `26 h 3 min`, `4 min` or `< 1 min`. */
const formatTimeLeft = (value: string): string => {
  const match = /^(?:(\d+)\.)?(\d+):(\d+):(\d+)/.exec(value);
  if (!match) return value;
  const [days, hours, minutes] = [match[1], match[2], match[3]].map((part) =>
    Number(part ?? 0)
  );
  const totalHours = days * 24 + hours;
  if (totalHours > 0) return `${totalHours} h ${minutes} min`;
  return minutes > 0 ? `${minutes} min` : '< 1 min';
};

/** Progress of a download, for people and screen readers. */
export const DownloadBar = ({ download }: { download: Download }) => {
  const intl = useIntl();
  const percent = Math.round(Math.min(1, Math.max(0, download.progress)) * 100);
  return (
    <div
      role="progressbar"
      aria-label={intl.formatMessage(messages.downloading, {
        progress: `${percent}%`,
      })}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent}
      className="h-1 w-full overflow-hidden rounded-full bg-gray-700"
    >
      <div
        className={`h-full ${
          download.state === 'warning' || download.state === 'review'
            ? 'bg-yellow-500'
            : 'bg-indigo-500'
        }`}
        style={{ width: `${percent}%` }}
      />
    </div>
  );
};

/** What a download says, as short text */
export const useDownloadText = () => {
  const intl = useIntl();
  return (download: Download): string => {
    const base = {
      queued: intl.formatMessage(messages.queued),
      importing: intl.formatMessage(messages.importing),
      matching: intl.formatMessage(messages.matching),
      review: intl.formatMessage(messages.review),
      tagging: intl.formatMessage(messages.tagging),
      warning: intl.formatMessage(messages.warning),
      downloading: intl.formatMessage(messages.downloading, {
        progress: intl.formatNumber(download.progress, { style: 'percent' }),
      }),
    }[download.state];
    return download.timeLeft && download.state === 'downloading'
      ? `${base} · ${intl.formatMessage(messages.timeLeft, {
          time: formatTimeLeft(download.timeLeft),
        })}`
      : base;
  };
};

/** Percentage and time left. A warning shows its message in a tooltip. */
export const DownloadBadge = ({ download }: { download: Download }) => {
  const text = useDownloadText()(download);
  const isWarning = download.state === 'warning';
  const badge = (
    <Badge
      badgeType={
        isWarning || download.state === 'review' ? 'warning' : 'primary'
      }
    >
      {text}
    </Badge>
  );
  if (!isWarning || !download.message) return badge;
  // Focusable, so the message is not for the mouse only
  return (
    <Tooltip
      content={download.message}
      tooltipConfig={{ followCursor: false, trigger: ['hover', 'focus'] }}
    >
      <span tabIndex={0} className="rounded-full">
        {badge}
        <span className="sr-only">{download.message}</span>
      </span>
    </Tooltip>
  );
};

/** Of an artist or album. Shows nothing if nobody requested it. */
const StatusBadge = ({
  status,
  download,
}: {
  status: MediaStatus;
  download?: Download | null;
}) => {
  const intl = useIntl();

  if (download) {
    return <DownloadBadge download={download} />;
  }

  switch (status) {
    case MediaStatus.AVAILABLE:
      return (
        <Badge badgeType="success">
          {intl.formatMessage(globalMessages.available)}
        </Badge>
      );
    case MediaStatus.PARTIALLY_AVAILABLE:
      return (
        <Badge badgeType="success">
          {intl.formatMessage(globalMessages.partiallyavailable)}
        </Badge>
      );
    case MediaStatus.PROCESSING:
      return (
        <Badge badgeType="primary">
          {intl.formatMessage(globalMessages.requested)}
        </Badge>
      );
    case MediaStatus.PENDING:
      return (
        <Badge badgeType="warning">
          {intl.formatMessage(globalMessages.pending)}
        </Badge>
      );
    case MediaStatus.DELETED:
      return (
        <Badge badgeType="danger">
          {intl.formatMessage(globalMessages.deleted)}
        </Badge>
      );
    case MediaStatus.BLOCKLISTED:
      return (
        <Badge badgeType="danger">
          {intl.formatMessage(globalMessages.blocklisted)}
        </Badge>
      );
    default:
      return null;
  }
};

export const RequestStatusBadge = ({ request }: { request: MusicRequest }) => {
  const intl = useIntl();

  switch (request.status) {
    case MediaRequestStatus.PENDING:
      return (
        <Badge badgeType="warning">
          {intl.formatMessage(globalMessages.pending)}
        </Badge>
      );
    case MediaRequestStatus.DECLINED:
      return (
        <Badge badgeType="danger">
          {intl.formatMessage(globalMessages.declined)}
        </Badge>
      );
    case MediaRequestStatus.FAILED:
      return (
        <Tooltip content={request.fulfillmentError}>
          <Badge badgeType="danger">
            {intl.formatMessage(globalMessages.failed)}
          </Badge>
        </Tooltip>
      );
    case MediaRequestStatus.COMPLETED:
      return (
        <Badge badgeType="success">
          {intl.formatMessage(globalMessages.completed)}
        </Badge>
      );
  }
  switch (request.fulfillmentState) {
    case 'needs_mapping':
      return (
        <Badge badgeType="warning">
          {intl.formatMessage(messages.needsMapping)}
        </Badge>
      );
    case 'retrying':
      return (
        <Tooltip content={request.fulfillmentError}>
          <Badge badgeType="warning">
            {intl.formatMessage(messages.waiting)}
          </Badge>
        </Tooltip>
      );
    case 'queued':
      return (
        <Badge badgeType="primary">
          {intl.formatMessage(messages.sending)}
        </Badge>
      );
    default: {
      const downloads = [request.artist, ...request.albums]
        .map(({ download }) => download)
        .filter((download): download is Download => !!download);
      // A problem first, else the one that is furthest along
      const shown =
        downloads.find(({ state }) => state === 'warning') ??
        [...downloads].sort((a, b) => b.progress - a.progress)[0];
      if (shown) {
        return (
          <span className="inline-flex items-center space-x-1">
            <DownloadBadge download={shown} />
            {downloads.length > 1 && (
              <Badge>
                {intl.formatMessage(messages.moreDownloads, {
                  count: downloads.length - 1,
                })}
              </Badge>
            )}
          </span>
        );
      }
      return (
        <Badge badgeType="primary">
          {intl.formatMessage(globalMessages.approved)}
        </Badge>
      );
    }
  }
};

export default StatusBadge;
