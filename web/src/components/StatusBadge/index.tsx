// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/StatusBadge/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Badge from '@app/components/Common/Badge';
import Tooltip from '@app/components/Common/Tooltip';
import globalMessages from '@app/i18n/globalMessages';
import type { MusicRequest } from '@app/types/request';
import defineMessages from '@app/utils/defineMessages';
import { MediaRequestStatus, MediaStatus } from '@server/constants/media';
import { useIntl } from 'react-intl';

const messages = defineMessages('components.StatusBadge', {
  needsMapping: 'Needs Mapping',
  waiting: 'Waiting for Lidarr',
  sending: 'Sending to Lidarr',
});

/** Of an artist or album. Shows nothing if nobody requested it. */
const StatusBadge = ({ status }: { status: MediaStatus }) => {
  const intl = useIntl();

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
    default:
      return (
        <Badge badgeType="primary">
          {intl.formatMessage(globalMessages.approved)}
        </Badge>
      );
  }
};

export default StatusBadge;
