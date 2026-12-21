// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/MovieDetails/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import LoadingSpinner from '@app/components/Common/LoadingSpinner';
import MediaHeader from '@app/components/Common/MediaHeader';
import { AlbumCard } from '@app/components/MusicCard';
import RequestButton from '@app/components/RequestButton';
import Slider from '@app/components/Slider';
import globalMessages from '@app/i18n/globalMessages';
import ErrorPage from '@app/pages/_error';
import {
  sourceNames,
  type Album,
  type AlbumSummary,
  type Track,
} from '@app/types/music';
import defineMessages from '@app/utils/defineMessages';
import { isOpen, refreshWhileBusy } from '@app/utils/downloads';
import Link from 'next/link';
import { useRouter } from 'next/router';
import { useIntl } from 'react-intl';
import useSWR from 'swr';

const messages = defineMessages('components.AlbumDetails', {
  album: 'Album',
  ep: 'EP',
  single: 'Single',
  other: 'Release',
  about: 'About',
  tracks: 'Tracks',
  tracksUnavailable: 'No track list is available for this album.',
  tracksSource:
    'Track list from {source}. It can differ from the edition you get.',
  disc: 'Disc {number}',
  trackcount: '{count, plural, one {# track} other {# tracks}}',
  releasedate: 'Release Date',
  type: 'Type',
  label: 'Label',
  genres: 'Genres',
  length: 'Length',
  source: 'Source',
  moreby: 'More by {artist}',
});

/** `4:05` or `1:02:07` */
const formatDuration = (seconds: number): string => {
  const parts = [
    Math.floor(seconds / 3600),
    Math.floor(seconds / 60) % 60,
    seconds % 60,
  ];
  const shown = parts[0] ? parts : parts.slice(1);
  return shown
    .map((part, index) => (index ? String(part).padStart(2, '0') : part))
    .join(':');
};

const TrackList = ({ tracks, artist }: { tracks: Track[]; artist: string }) => {
  const intl = useIntl();
  const discs = [...new Set(tracks.map((track) => track.disc))];

  return (
    <>
      {discs.map((disc) => (
        <div key={disc} className="mt-4">
          {discs.length > 1 && (
            <h3 className="mb-2 font-bold text-gray-300">
              {intl.formatMessage(messages.disc, { number: disc })}
            </h3>
          )}
          <ol className="divide-y divide-gray-700 rounded-lg border border-gray-700 bg-gray-900">
            {tracks
              .filter((track) => track.disc === disc)
              .map((track) => (
                <li
                  key={track.position}
                  className="flex items-center px-4 py-2 text-sm"
                >
                  <span className="w-8 flex-shrink-0 text-gray-500">
                    {track.position}
                  </span>
                  <span className="min-w-0 flex-1 truncate text-gray-200">
                    {track.title}
                    {track.artist && track.artist !== artist && (
                      <span className="text-gray-400"> · {track.artist}</span>
                    )}
                  </span>
                  <span className="ml-4 text-gray-400">
                    {formatDuration(track.duration)}
                  </span>
                </li>
              ))}
          </ol>
        </div>
      ))}
    </>
  );
};

const AlbumDetails = () => {
  const intl = useIntl();
  const router = useRouter();
  const { data, error } = useSWR<Album>(
    `/api/v1/album/${router.query.albumId}`,
    { refreshInterval: refreshWhileBusy }
  );
  const { data: discography } = useSWR<AlbumSummary[]>(
    data ? `/api/v1/artist/${data.artist.id}/albums` : null,
    { refreshInterval: refreshWhileBusy }
  );

  if (error && !data) {
    return <ErrorPage statusCode={error.response?.status ?? 500} />;
  }
  if (!data) {
    return <LoadingSpinner />;
  }

  const others = (discography ?? [])
    .filter((album) => album.id !== data.id && album.title !== data.title)
    .slice(0, 20);
  const facts = [
    {
      name: messages.type,
      value: [
        intl.formatMessage(messages[data.albumType]),
        ...data.secondaryTypes,
      ].join(', '),
    },
    {
      name: messages.releasedate,
      value:
        data.releaseDate &&
        intl.formatDate(data.releaseDate, {
          year: 'numeric',
          month: 'long',
          day: 'numeric',
          timeZone: 'UTC',
        }),
    },
    { name: messages.label, value: data.label },
    {
      name: messages.length,
      value: data.duration > 0 && formatDuration(data.duration),
    },
    { name: messages.genres, value: data.genres.slice(0, 5).join(', ') },
    { name: messages.source, value: sourceNames[data.source] },
  ].filter((fact) => fact.value);

  return (
    <MediaHeader
      title={data.title}
      year={data.releaseDate?.slice(0, 4)}
      disambiguation={data.disambiguation}
      image={data.image}
      backdrop={data.image}
      blurBackdrop
      status={data.status}
      download={data.download}
      lossy={data.lossy}
      actions={
        isOpen(data) && <RequestButton artist={data.artist} album={data} />
      }
      attributes={[
        <Link key="artist" href={`/artist/${data.artist.id}`}>
          {data.artist.name}
        </Link>,
        intl.formatMessage(messages[data.albumType]),
        data.trackCount > 0 &&
          intl.formatMessage(messages.trackcount, { count: data.trackCount }),
      ]}
    >
      <div className="media-overview">
        <div className="media-overview-left">
          {data.overview && (
            <div className="mb-8">
              <h2>{intl.formatMessage(messages.about)}</h2>
              <p className="whitespace-pre-line">{data.overview}</p>
            </div>
          )}
          <h2>{intl.formatMessage(messages.tracks)}</h2>
          {data.tracks.length > 0 ? (
            <TrackList tracks={data.tracks} artist={data.artist.name} />
          ) : (
            <p>{intl.formatMessage(messages.tracksUnavailable)}</p>
          )}
          {data.tracksSource && (
            <p>
              {intl.formatMessage(messages.tracksSource, {
                source: sourceNames[data.tracksSource],
              })}
            </p>
          )}
        </div>
        <div className="media-overview-right">
          <div className="media-facts">
            {facts.map((fact) => (
              <div className="media-fact" key={fact.name.id}>
                <span>{intl.formatMessage(fact.name)}</span>
                <span className="media-fact-value">{fact.value}</span>
              </div>
            ))}
          </div>
        </div>
      </div>
      {others.length > 0 && (
        <>
          <div className="slider-header">
            <Link href={`/artist/${data.artist.id}`} className="slider-title">
              <span>
                {intl.formatMessage(messages.moreby, {
                  artist: data.artist.name,
                })}
              </span>
            </Link>
          </div>
          <Slider
            sliderKey={`more-${data.id}`}
            isLoading={false}
            emptyMessage={intl.formatMessage(globalMessages.noresults)}
            items={others.map((album) => (
              <AlbumCard key={album.id} album={album} />
            ))}
          />
        </>
      )}
    </MediaHeader>
  );
};

export default AlbumDetails;
