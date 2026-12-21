import Badge from '@app/components/Common/Badge';
import type { FallbackState } from '@app/types/fallback';
import defineMessages from '@app/utils/defineMessages';
import { useIntl } from 'react-intl';

const messages = defineMessages('components.Fallback.StateBadge', {
  matching: 'Finding sources',
  review: 'Needs review',
  queued: 'Queued',
  downloading: 'Downloading',
  tagging: 'Tagging',
  importing: 'Importing',
  done: 'Done',
  failed: 'Failed',
  cancelled: 'Cancelled',
});

const types = {
  matching: 'primary',
  review: 'warning',
  queued: 'primary',
  downloading: 'primary',
  tagging: 'primary',
  importing: 'primary',
  done: 'success',
  failed: 'danger',
  cancelled: 'default',
} as const;

export const ACTIVE_STATES: FallbackState[] = [
  'matching',
  'queued',
  'downloading',
  'tagging',
  'importing',
];

/** Where a fallback job is, as a badge. */
const StateBadge = ({ state }: { state: FallbackState }) => {
  const intl = useIntl();
  return (
    <Badge badgeType={types[state]}>
      {intl.formatMessage(messages[state])}
    </Badge>
  );
};

export default StateBadge;
