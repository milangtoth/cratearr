import type { AlbumSummary } from '@app/types/music';
import defineMessages from '@app/utils/defineMessages';

export const groupMessages = defineMessages('components.ArtistDetails', {
  albums: 'Albums',
  eps: 'EPs',
  singles: 'Singles',
  compilations: 'Compilations',
  live: 'Live',
  others: 'Other Releases',
});

export type AlbumGroup = keyof typeof groupMessages;

const groups: AlbumGroup[] = [
  'albums',
  'eps',
  'singles',
  'live',
  'compilations',
  'others',
];

const groupOf = (album: AlbumSummary): AlbumGroup => {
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

/** An artist's albums by kind, without empty groups. */
export const groupAlbums = (
  albums: AlbumSummary[]
): { group: AlbumGroup; members: AlbumSummary[] }[] =>
  groups
    .map((group) => ({
      group,
      members: albums.filter((album) => groupOf(album) === group),
    }))
    .filter(({ members }) => members.length > 0);
