// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/MovieDetails/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import CachedImage from '@app/components/Common/CachedImage';
import PageTitle from '@app/components/Common/PageTitle';
import LossyBadge from '@app/components/Fallback/LossyBadge';
import StatusBadge, { DownloadBar } from '@app/components/StatusBadge';
import type { Download, Lossy } from '@app/types/music';
import { MusicalNoteIcon, UserIcon } from '@heroicons/react/24/solid';
import { MediaStatus } from '@server/constants/media';
import { Fragment, type ReactNode } from 'react';

interface MediaHeaderProps {
  title: string;
  year?: string;
  /** Tells music with the same name apart. */
  disambiguation: string;
  image: string | null;
  backdrop: string | null;
  /** For a square cover, which is too small to fill the page. */
  blurBackdrop?: boolean;
  isArtist?: boolean;
  attributes: ReactNode[];
  status?: MediaStatus;
  download?: Download | null;
  lossy?: Lossy | null;
  /** Buttons */
  actions?: ReactNode;
  /** The rest of the page */
  children: ReactNode;
}

/** The top of an artist or album page, and the picture behind it. */
const MediaHeader = ({
  title,
  year,
  disambiguation,
  image,
  backdrop,
  blurBackdrop = false,
  isArtist = false,
  attributes,
  status,
  download,
  lossy,
  actions,
  children,
}: MediaHeaderProps) => {
  const Icon = isArtist ? UserIcon : MusicalNoteIcon;

  return (
    <div className="media-page" style={{ height: 493 }}>
      {backdrop && (
        <div className="media-page-bg-image overflow-hidden">
          <CachedImage
            type="music"
            alt=""
            src={backdrop}
            className={blurBackdrop ? 'scale-110 blur-2xl' : ''}
            style={{ width: '100%', height: '100%', objectFit: 'cover' }}
            fill
            priority
          />
          <div
            className="absolute inset-0"
            style={{
              backgroundImage:
                'linear-gradient(180deg, rgba(17, 24, 39, 0.47) 0%, rgba(17, 24, 39, 1) 100%)',
            }}
          />
        </div>
      )}
      <PageTitle title={title} />
      <div className="media-header">
        <div className="media-poster">
          <div className="relative aspect-square w-full bg-gray-800">
            {image ? (
              <CachedImage
                type="music"
                src={image}
                alt=""
                style={{ width: '100%', height: '100%', objectFit: 'cover' }}
                fill
                priority
              />
            ) : (
              <Icon className="absolute inset-0 m-auto h-1/3 text-gray-600" />
            )}
          </div>
        </div>
        <div className="media-title">
          {status !== undefined && status !== MediaStatus.UNKNOWN && (
            <div className="media-status">
              <span className="inline-flex flex-wrap items-center gap-2">
                <StatusBadge status={status} download={download} />
                <LossyBadge lossy={lossy} />
              </span>
              {download && (
                <div className="mt-2 w-40">
                  <DownloadBar download={download} />
                </div>
              )}
            </div>
          )}
          <h1 data-testid="media-title">
            {title} {year && <span className="media-year">({year})</span>}
          </h1>
          {disambiguation && (
            <span className="text-sm text-gray-400">{disambiguation}</span>
          )}
          <span className="media-attributes">
            {attributes.filter(Boolean).map((attribute, index) => (
              <Fragment key={index}>
                {index > 0 && <span>|</span>}
                <span>{attribute}</span>
              </Fragment>
            ))}
          </span>
        </div>
        {actions && <div className="media-actions">{actions}</div>}
      </div>
      {children}
    </div>
  );
};

export default MediaHeader;
