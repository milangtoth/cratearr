import Badge from '@app/components/Common/Badge';
import Tooltip from '@app/components/Common/Tooltip';
import useSettings from '@app/hooks/useSettings';
import type { Lossy } from '@app/types/music';
import defineMessages from '@app/utils/defineMessages';
import { useIntl } from 'react-intl';

const messages = defineMessages('components.Fallback.LossyBadge', {
  lossy: 'Lossy',
  details: 'Not lossless: {details}. A better copy from Lidarr replaces it.',
  kbps: '{kbps} kbps',
});

/** Codec and bitrate, as in "OPUS, 128 kbps". */
export const useLossyDetails = () => {
  const intl = useIntl();
  return ({ codec, bitrateKbps }: Lossy): string =>
    [
      codec.toUpperCase(),
      bitrateKbps
        ? intl.formatMessage(messages.kbps, { kbps: bitrateKbps })
        : '',
    ]
      .filter(Boolean)
      .join(', ');
};

interface LossyBadgeProps {
  lossy?: Lossy | null;
  /** Leave off inside a link, which is focusable already. */
  focusable?: boolean;
}

/** For music the fallback fetched. Shows nothing while the fallback is off. */
const LossyBadge = ({ lossy, focusable = true }: LossyBadgeProps) => {
  const intl = useIntl();
  const { currentSettings } = useSettings();
  const lossyDetails = useLossyDetails();
  if (!lossy || !currentSettings.fallbackEnabled) return null;

  const text = intl.formatMessage(messages.details, {
    details: lossyDetails(lossy),
  });
  const badge = (
    <span
      tabIndex={focusable ? 0 : undefined}
      // Inside a link there is no room for a tooltip
      title={focusable ? undefined : text}
      className="inline-flex rounded-full"
    >
      <Badge badgeType="warning">{intl.formatMessage(messages.lossy)}</Badge>
      <span className="sr-only">{text}</span>
    </span>
  );
  if (!focusable) return badge;
  return (
    <Tooltip
      content={text}
      tooltipConfig={{ followCursor: false, trigger: ['hover', 'focus'] }}
    >
      {badge}
    </Tooltip>
  );
};

export default LossyBadge;
