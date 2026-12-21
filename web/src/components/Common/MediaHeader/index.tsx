// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/MovieDetails/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import CachedImage from '@app/components/Common/CachedImage';
import PageTitle from '@app/components/Common/PageTitle';
import { MusicalNoteIcon, UserIcon } from '@heroicons/react/24/solid';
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
      </div>
      {children}
    </div>
  );
};

export default MediaHeader;
