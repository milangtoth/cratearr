// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/TvDetails/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import MediaHeader from '@app/components/Common/MediaHeader';
import { AlbumCard, ArtistCard } from '@app/components/MusicCard';
import Slider from '@app/components/Slider';
import globalMessages from '@app/i18n/globalMessages';
import ErrorPage from '@app/pages/_error';
import {
  sourceNames,
  type AlbumSummary,
  type Artist,
  type ArtistSummary,
} from '@app/types/music';
import defineMessages from '@app/utils/defineMessages';
import { useRouter } from 'next/router';
import { useState } from 'react';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.ArtistDetails', {
  artist: 'Artist',
  about: 'About',
  readmore: 'Read more',
  readless: 'Read less',
  biographySource: 'Biography from {source}',
  albums: 'Albums',
  eps: 'EPs',
  singles: 'Singles',
  compilations: 'Compilations',
  live: 'Live',
  others: 'Other Releases',
  noalbums: 'No albums found.',
  albumserror: "The albums can't be loaded right now.",
  albumcount: '{count, plural, one {# release} other {# releases}}',
  related: 'Related Artists',
});

const LONG_TEXT = 600;

type Group = 'albums' | 'eps' | 'singles' | 'live' | 'compilations' | 'others';
const groups: Group[] = [
  'albums',
  'eps',
  'singles',
  'live',
  'compilations',
  'others',
];

const groupOf = (album: AlbumSummary): Group => {
  if (album.secondaryTypes.includes('live')) return 'live';
  if (album.secondaryTypes.includes('compilation')) return 'compilations';
  if (album.secondaryTypes.length > 0) return 'others';
  switch (album.albumType) {
    case 'album':
      return 'albums';
    case 'ep':
      return 'eps';
    case 'single':
      return 'singles';
    default:
      return 'others';
  }
};

const Biography = ({ artist }: { artist: Artist }) => {
  const intl = useIntl();
  const [isOpen, setIsOpen] = useState(false);
  const isLong = artist.overview.length > LONG_TEXT;

  return (
    <div className="media-overview">
      <div className="media-overview-left">
        <h2>{intl.formatMessage(messages.about)}</h2>
        <p
          className={`whitespace-pre-line ${
            isLong && !isOpen ? 'line-clamp-5' : ''
          }`}
        >
          {artist.overview}
        </p>
        <div className="mt-2 flex space-x-4 text-sm text-gray-500">
          {isLong && (
            <button
              type="button"
              className="text-indigo-400 hover:underline"
              onClick={() => setIsOpen(!isOpen)}
            >
              {intl.formatMessage(
                isOpen ? messages.readless : messages.readmore
              )}
            </button>
          )}
          {artist.overviewSource && (
            <span>
              {intl.formatMessage(messages.biographySource, {
                source: sourceNames[artist.overviewSource],
              })}
            </span>
          )}
        </div>
      </div>
    </div>
  );
};

const ArtistDetails = () => {
  const intl = useIntl();
  const router = useRouter();
  const url = `/api/v1/artist/${router.query.artistId}`;
  const { data, error } = useSWR<Artist>(url);
  const { data: albums, error: albumsError } = useSWR<AlbumSummary[]>(
    `${url}/albums`
  );
  const { data: related } = useSWR<ArtistSummary[]>(`${url}/related`);

  if (error && !data) {
    return <ErrorPage statusCode={error.response?.status ?? 500} />;
  }
  if (!data) {
    return <LoadingSpinner />;
  }

  return (
    <MediaHeader
      title={data.name}
      disambiguation={data.disambiguation}
      image={data.image}
      backdrop={data.backdrop}
      isArtist
      attributes={[
        intl.formatMessage(messages.artist),
        albums &&
          albums.length > 0 &&
          intl.formatMessage(messages.albumcount, { count: albums.length }),
        data.genres.slice(0, 3).join(', '),
      ]}
    >
      {data.overview && <Biography artist={data} />}
      {!albums && !albumsError && <LoadingSpinner />}
      {(albumsError || albums?.length === 0) && (
        <p className="mt-8 text-gray-400">
          {intl.formatMessage(
            albumsError ? messages.albumserror : messages.noalbums
          )}
        </p>
      )}
      {groups.map((group) => {
        const members = albums?.filter((album) => groupOf(album) === group);
        return (
          !!members?.length && (
            <section key={group}>
              <div className="slider-header">
                <h2 className="slider-title">
                  {intl.formatMessage(messages[group])}
                </h2>
              </div>
              <ul className="cards-vertical">
                {members.map((album) => (
                  <li key={album.id}>
                    <AlbumCard album={album} canExpand />
                  </li>
                ))}
              </ul>
            </section>
          )
        );
      })}
      {!!related?.length && (
        <>
          <div className="slider-header">
            <h2 className="slider-title">
              {intl.formatMessage(messages.related)}
            </h2>
          </div>
          <Slider
            sliderKey={`related-${data.id}`}
            isLoading={false}
            emptyMessage={intl.formatMessage(globalMessages.noresults)}
            items={related.map((artist) => (
              <ArtistCard key={artist.id} artist={artist} />
            ))}
          />
        </>
      )}
    </MediaHeader>
  );
};

export default ArtistDetails;
