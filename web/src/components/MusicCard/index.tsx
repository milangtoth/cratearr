// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/PersonCard/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import CachedImage from '@app/components/Common/CachedImage';
import StatusBadgeMini from '@app/components/Common/StatusBadgeMini';
import LossyBadge from '@app/components/Fallback/LossyBadge';
import { DownloadBar, useDownloadText } from '@app/components/StatusBadge';
import globalMessages from '@app/i18n/globalMessages';
import type {
  AlbumSummary,
  ArtistSummary,
  Download,
  Lossy,
} from '@app/types/music';
import defineMessages from '@app/utils/defineMessages';
import { MusicalNoteIcon, UserIcon } from '@heroicons/react/24/solid';
import { MediaStatus } from '@server/constants/media';
import Link from 'next/link';
import { useState } from 'react';
import { useIntl, type MessageDescriptor } from 'react-intl';

const messages = defineMessages('components.MusicCard', {
  artist: 'Artist',
});

const statusMessages: Partial<Record<MediaStatus, MessageDescriptor>> = {
  [MediaStatus.AVAILABLE]: globalMessages.available,
  [MediaStatus.PARTIALLY_AVAILABLE]: globalMessages.partiallyavailable,
  [MediaStatus.DELETED]: globalMessages.deleted,
  [MediaStatus.PROCESSING]: globalMessages.requested,
  [MediaStatus.PENDING]: globalMessages.pending,
  [MediaStatus.BLOCKLISTED]: globalMessages.blocklisted,
};

interface CardProps {
  href: string;
  title: string;
  subtitle: string;
  image: string | null;
  status?: MediaStatus;
  download?: Download | null;
  lossy?: Lossy | null;
  round?: boolean;
  /** Fill the grid cell instead of using a slider's fixed width. */
  canExpand?: boolean;
}

const Card = ({
  href,
  title,
  subtitle,
  image,
  status,
  download,
  lossy,
  round = false,
  canExpand = false,
}: CardProps) => {
  const [failed, setFailed] = useState(false);
  const intl = useIntl();
  const downloadText = useDownloadText();
  const statusMessage = status && statusMessages[status];
  const statusLabel = download
    ? downloadText(download)
    : statusMessage && intl.formatMessage(statusMessage);
  const Icon = round ? UserIcon : MusicalNoteIcon;

  return (
    <Link
      href={href}
      title={title}
      className={`relative block rounded-xl bg-gray-800 p-2 text-white shadow ring-1 ring-gray-700 transition duration-150 ease-in-out hover:bg-gray-700 hover:ring-gray-500 focus-visible:bg-gray-700 focus-visible:ring-gray-500 ${
        canExpand ? 'w-full' : 'w-36 md:w-44'
      }`}
    >
      <div
        className={`relative aspect-square w-full overflow-hidden bg-gray-900 ring-1 ring-gray-700 ${
          round ? 'rounded-full' : 'rounded-lg'
        }`}
      >
        {image && !failed ? (
          <CachedImage
            type="music"
            src={image}
            alt=""
            style={{ width: '100%', height: '100%', objectFit: 'cover' }}
            fill
            onError={() => setFailed(true)}
          />
        ) : (
          <Icon className="absolute inset-0 m-auto h-1/3 text-gray-600" />
        )}
      </div>
      {status !== undefined && status !== MediaStatus.UNKNOWN && (
        <div className="absolute right-3 top-3">
          <StatusBadgeMini status={status} inProgress={!!download} />
        </div>
      )}
      {lossy && (
        <div className="absolute left-3 top-3">
          <LossyBadge lossy={lossy} focusable={false} />
        </div>
      )}
      <div className={`px-1 pt-2 ${round ? 'text-center' : ''}`}>
        <div className="truncate text-sm font-bold">{title}</div>
        <div className="h-5 truncate text-sm text-gray-400">{subtitle}</div>
        {download && (
          <div className="mt-1">
            <DownloadBar download={download} />
          </div>
        )}
        {statusLabel && <span className="sr-only">{statusLabel}</span>}
      </div>
    </Link>
  );
};

export const ArtistCard = ({
  artist,
  canExpand,
}: {
  artist: ArtistSummary;
  canExpand?: boolean;
}) => {
  const intl = useIntl();
  return (
    <Card
      href={`/artist/${artist.id}`}
      title={artist.name}
      subtitle={artist.disambiguation || intl.formatMessage(messages.artist)}
      image={artist.image}
      status={artist.status}
      download={artist.download}
      round
      canExpand={canExpand}
    />
  );
};

export const AlbumCard = ({
  album,
  showArtist = false,
  canExpand,
}: {
  album: AlbumSummary;
  showArtist?: boolean;
  canExpand?: boolean;
}) => (
  <Card
    href={`/album/${album.id}`}
    title={album.title}
    subtitle={[album.releaseDate?.slice(0, 4), showArtist && album.artist.name]
      .filter(Boolean)
      .join(' · ')}
    image={album.image}
    status={album.status}
    download={album.download}
    lossy={album.lossy}
    canExpand={canExpand}
  />
);

export const PlaceholderCard = () => (
  <div className="w-full animate-pulse rounded-xl bg-gray-800 p-2 ring-1 ring-gray-700">
    <div className="aspect-square w-full rounded-lg bg-gray-700" />
    <div className="h-12" />
  </div>
);
